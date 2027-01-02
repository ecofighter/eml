//! パッケージのテスト。`manifest_`のテストはmanifestの読み手を直接呼び、返った誤りを`error:`の行にした文を確かめる
//! (docs/spec/modules.mdの「manifest」)。ほかのテストは一時のディレクトリにパッケージを置き、そこで`eml`を子として
//! 流して、終了コードと標準エラーを確かめる (docs/spec/modules.mdの「パッケージ」「manifestの探し方」)。1つのテストが
//! 流す子は高々3つである。

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eml_cli::package::{DepEntry, Manifest};

use crate::common::{Guard, collect_within, drain, temp_project};

/// 表示するパッケージのディレクトリ。誤りの文はmanifestを`app/eml.toml`と示す。
const SHOWN: &str = "app/";

/// `files`を置いたディレクトリでmanifestを読む。`label`はテストごとに違うディレクトリの名前である。
fn read(label: &str, files: &[(&str, &str)]) -> Result<Manifest, String> {
    let dir = temp_project(&format!("manifest-{label}"), files);
    let result = Manifest::read(&dir, SHOWN);
    fs::remove_dir_all(&dir).unwrap();
    result.map_err(|error| format!("error: {error}"))
}

/// manifestの本文ごとに、読み手が返す誤りの行を集める。
fn refusals(label: &str, texts: &[&str]) -> Vec<String> {
    texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            read(&format!("{label}-{i}"), &[("eml.toml", text)])
                .expect_err("the manifest is refused")
        })
        .collect()
}

fn entry(path: &str, package: Option<&str>, unsafe_ok: bool) -> DepEntry {
    DepEntry {
        path: path.to_string(),
        package: package.map(str::to_string),
        unsafe_ok,
    }
}

#[test]
fn manifest_reads_every_field() {
    let manifest = read(
        "full",
        &[
            (
                "eml.toml",
                r#"[package]
name = "compiler"
[lib]
path = "code/lib"
[dependencies]
abi = { path = "../abi" }
rt = { path = "../x", package = "runtime" }
cm = { path = "/opt/cmath", unsafe = true }
[dev-dependencies]
testing = { path = "testing" }
"#,
            ),
            ("code/lib/A.em", ""),
        ],
    )
    .unwrap();
    assert_eq!(
        manifest,
        Manifest {
            name: "compiler".to_string(),
            lib_path: Some("code/lib".to_string()),
            dependencies: BTreeMap::from([
                ("abi".to_string(), entry("../abi", None, false)),
                ("cm".to_string(), entry("/opt/cmath", None, true)),
                ("rt".to_string(), entry("../x", Some("runtime"), false)),
            ]),
            dev_dependencies: BTreeMap::from([(
                "testing".to_string(),
                entry("testing", None, false)
            )]),
        }
    );
}

#[test]
fn manifest_without_a_library_or_dependencies_has_the_default_library_path() {
    let manifest = read("minimal", &[("eml.toml", "[package]\nname = \"app\"\n")]).unwrap();
    assert_eq!(manifest.lib_path, None);
    assert_eq!(manifest.library(), "src");
    assert!(manifest.dependencies.is_empty());
    assert!(manifest.dev_dependencies.is_empty());
}

#[test]
fn manifest_that_cannot_be_read_is_refused() {
    // OSの誤りの文はOSごとに違うので、前置きだけを確かめる
    let missing = read("missing", &[]).unwrap_err();
    assert!(
        missing.starts_with("error: cannot read `app/eml.toml`: "),
        "{missing}"
    );
    let dir = temp_project("manifest-not-utf8", &[]);
    fs::write(dir.join("eml.toml"), [b'[', 0xff, b']']).unwrap();
    let result = Manifest::read(&dir, SHOWN);
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        format!("error: {}", result.unwrap_err()),
        "error: cannot read `app/eml.toml`: not valid UTF-8"
    );
}

#[test]
fn manifest_syntax_errors_come_from_the_toml_reader() {
    for refusal in refusals(
        "syntax",
        &[
            "[package\nname = \"app\"\n",
            "[package]\nname = \"a\"\nname = \"b\"\n",
        ],
    ) {
        assert!(refusal.starts_with("error: `app/eml.toml`: "), "{refusal}");
        assert!(refusal.contains("line "), "{refusal}");
    }
}

#[test]
fn manifest_dates_and_times_are_refused_before_the_schema() {
    assert_eq!(
        refusals(
            "datetime",
            &[
                "[package]\nname = \"app\"\nbuilt = 1979-05-27\n",
                "version = 1\n[package]\nname = \"app\"\n[dependencies]\na = { path = \"a\", at = 07:32:00 }\n",
                "stamps = [1, [1979-05-27T07:32:00Z]]\n[package]\nname = \"app\"\n",
                "\"a b\" = 1979-05-27\n",
            ],
        ),
        [
            "error: `app/eml.toml`: `package.built` is a date or time, which a manifest cannot hold",
            "error: `app/eml.toml`: `dependencies.a.at` is a date or time, which a manifest cannot hold",
            "error: `app/eml.toml`: `stamps[1][0]` is a date or time, which a manifest cannot hold",
            "error: `app/eml.toml`: `\"a b\"` is a date or time, which a manifest cannot hold",
        ]
    );
}

#[test]
fn manifest_unknown_fields_are_refused_at_every_depth() {
    assert_eq!(
        refusals(
            "unknown",
            &[
                "[package]\nname = \"app\"\n[workspace]\n",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
                "[package]\nname = \"app\"\nedition = \"2024\"\n",
                "[package]\nname = \"app\"\n[lib]\npath = \"src\"\nexports = []\n",
                "[package]\nname = \"app\"\n[dependencies]\na = { path = \"a\", version = \"1\" }\n",
                "[package]\nname = \"app\"\n[[bin]]\nname = \"x\"\n",
            ],
        ),
        [
            "error: `app/eml.toml`: unknown field `workspace`",
            "error: `app/eml.toml`: unknown field `package.version`",
            "error: `app/eml.toml`: unknown field `package.edition`",
            "error: `app/eml.toml`: unknown field `lib.exports`",
            "error: `app/eml.toml`: unknown field `dependencies.a.version`",
            "error: `app/eml.toml`: unknown field `bin`",
        ]
    );
}

#[test]
fn manifest_missing_fields_are_refused() {
    assert_eq!(
        refusals(
            "missing-field",
            &[
                "",
                "[lib]\npath = \"src\"\n",
                "[package]\n",
                "[package]\nname = \"app\"\n[dev-dependencies]\nt = { package = \"testing\" }\n",
            ],
        ),
        [
            "error: `app/eml.toml`: missing field `package`",
            "error: `app/eml.toml`: missing field `package`",
            "error: `app/eml.toml`: missing field `package.name`",
            "error: `app/eml.toml`: missing field `dev-dependencies.t.path`",
        ]
    );
}

#[test]
fn manifest_fields_of_the_wrong_type_are_refused() {
    assert_eq!(
        refusals(
            "type",
            &[
                "package = \"app\"\n",
                "[package]\nname = 1\n",
                "lib = \"src\"\n[package]\nname = \"app\"\n",
                "[package]\nname = \"app\"\n[lib]\npath = [\"src\"]\n",
                "dependencies = 1\n[package]\nname = \"app\"\n",
                "[package]\nname = \"app\"\n[dependencies]\nabi = \"1.0\"\n",
                "[package]\nname = \"app\"\n[dependencies]\nabi = { path = 1 }\n",
                "[package]\nname = \"app\"\n[dev-dependencies]\nt = { path = \"t\", package = true }\n",
            ],
        ),
        [
            "error: `app/eml.toml`: `package` must be a table",
            "error: `app/eml.toml`: `package.name` must be a string",
            "error: `app/eml.toml`: `lib` must be a table",
            "error: `app/eml.toml`: `lib.path` must be a string",
            "error: `app/eml.toml`: `dependencies` must be a table",
            "error: `app/eml.toml`: `dependencies.abi` must be a table",
            "error: `app/eml.toml`: `dependencies.abi.path` must be a string",
            "error: `app/eml.toml`: `dev-dependencies.t.package` must be a string",
        ]
    );
}

#[test]
fn manifest_dependency_unsafe_must_be_a_boolean() {
    assert_eq!(
        refusals(
            "unsafe-type",
            &[
                "[package]\nname = \"app\"\n[dependencies]\ncm = { path = \"../cm\", unsafe = \"true\" }\n",
                "[package]\nname = \"app\"\n[dependencies]\ncm = { path = \"../cm\", unsafe = 1 }\n",
                "[package]\nname = \"app\"\n[dev-dependencies]\ncm = { path = \"../cm\", unsafe = \"true\" }\n",
                "[package]\nname = \"app\"\n[dev-dependencies.cm]\npath = \"../cm\"\nunsafe = 1\n",
            ],
        ),
        [
            "error: `app/eml.toml`: `dependencies.cm.unsafe` must be a boolean",
            "error: `app/eml.toml`: `dependencies.cm.unsafe` must be a boolean",
            "error: `app/eml.toml`: `dev-dependencies.cm.unsafe` must be a boolean",
            "error: `app/eml.toml`: `dev-dependencies.cm.unsafe` must be a boolean",
        ]
    );
}

#[test]
fn manifest_dependency_unsafe_defaults_to_false() {
    let manifest = read(
        "unsafe-default",
        &[(
            "eml.toml",
            r#"[package]
name = "app"
[dependencies]
a = { path = "../a" }
b = { path = "../b", unsafe = true }
c = { path = "../c", unsafe = false }
[dev-dependencies]
d = { path = "d" }
e = { path = "e", unsafe = true }
"#,
        )],
    )
    .unwrap();
    let bits = |entries: &BTreeMap<String, DepEntry>| {
        entries
            .iter()
            .map(|(key, entry)| (key.clone(), entry.unsafe_ok))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        bits(&manifest.dependencies),
        [
            ("a".to_string(), false),
            ("b".to_string(), true),
            ("c".to_string(), false)
        ]
    );
    assert_eq!(
        bits(&manifest.dev_dependencies),
        [("d".to_string(), false), ("e".to_string(), true)]
    );
}

#[test]
fn manifest_names_and_keys_must_be_lowercase_identifiers() {
    assert_eq!(
        refusals(
            "invalid-name",
            &[
                "[package]\nname = \"Compiler\"\n",
                "[package]\nname = \"forall\"\n",
                "[package]\nname = \"9lives\"\n",
                "[package]\nname = \"app\"\n[dependencies]\nmy-dep = { path = \"x\" }\n",
                "[package]\nname = \"app\"\n[dev-dependencies]\nlet = { path = \"x\" }\n",
                // 形の誤りは予約した名前より先に報告する
                "[package]\nname = \"std\"\n[dependencies]\nBad = { path = \"x\" }\n",
            ],
        ),
        [
            "error: `app/eml.toml`: `Compiler` is not a valid package name: it matches `[a-z][a-z0-9_]*` and is not a keyword",
            "error: `app/eml.toml`: `forall` is not a valid package name: it matches `[a-z][a-z0-9_]*` and is not a keyword",
            "error: `app/eml.toml`: `9lives` is not a valid package name: it matches `[a-z][a-z0-9_]*` and is not a keyword",
            "error: `app/eml.toml`: `my-dep` is not a valid dependency key: it matches `[a-z][a-z0-9_]*` and is not a keyword",
            "error: `app/eml.toml`: `let` is not a valid dependency key: it matches `[a-z][a-z0-9_]*` and is not a keyword",
            "error: `app/eml.toml`: `Bad` is not a valid dependency key: it matches `[a-z][a-z0-9_]*` and is not a keyword",
        ]
    );
}

#[test]
fn manifest_reserved_names_and_keys_are_refused() {
    assert_eq!(
        refusals(
            "reserved",
            &[
                "[package]\nname = \"alloc\"\n",
                "[package]\nname = \"core\"\n",
                "[package]\nname = \"app\"\n[dependencies]\nstd = { path = \"x\" }\n",
                "[package]\nname = \"app\"\n[dev-dependencies]\nalloc = { path = \"x\" }\n",
            ],
        ),
        [
            "error: `app/eml.toml`: the package name `alloc` is reserved",
            "error: `app/eml.toml`: the package name `core` is reserved; `core` and `std` are always available",
            "error: `app/eml.toml`: the dependency key `std` is reserved; `core` and `std` are always available",
            "error: `app/eml.toml`: the dependency key `alloc` is reserved",
        ]
    );
}

#[test]
fn manifest_library_path_is_plain_directory_names() {
    let texts = [
        "",
        ".",
        "./src",
        "src/",
        "a//b",
        "../src",
        "src/..",
        "/abs",
        "a\\b",
        "tests",
        "tests/lib",
        "examples",
        "benches/x",
        // ドライブの前置きと`:`は、どのOSでも誤りである
        "C:/lib",
        "c:lib",
        "src/a:b",
    ]
    .map(|path| {
        format!(
            "[package]\nname = \"app\"\n[lib]\npath = \"{}\"\n",
            path.replace('\\', "\\\\")
        )
    });
    let texts = texts.iter().map(String::as_str).collect::<Vec<_>>();
    for refusal in refusals("lib-shape", &texts) {
        assert_eq!(
            refusal,
            "error: `app/eml.toml`: `lib.path` must be one or more directory names joined by `/`, without `.` or `..`, outside `tests`, `examples` and `benches`"
        );
    }
    // `tests`で始まるだけの名前は普通の要素である
    let manifest = read(
        "lib-testsuite",
        &[
            (
                "eml.toml",
                "[package]\nname = \"app\"\n[lib]\npath = \"testsuite/lib\"\n",
            ),
            ("testsuite/lib/A.em", ""),
        ],
    )
    .unwrap();
    assert_eq!(manifest.library(), "testsuite/lib");
}

#[test]
fn manifest_dependency_paths_use_forward_slashes() {
    assert_eq!(
        refusals(
            "backslash",
            &[
                "[package]\nname = \"app\"\n[dependencies]\nabi = { path = '..\\abi' }\n",
                "[package]\nname = \"app\"\n[dev-dependencies]\nt = { path = 'helpers\\t' }\n",
            ],
        ),
        [
            "error: `app/eml.toml`: `dependencies.abi.path` must use `/` between directory names",
            "error: `app/eml.toml`: `dev-dependencies.t.path` must use `/` between directory names",
        ]
    );
}

#[test]
fn manifest_written_library_path_must_be_a_directory() {
    let text = "[package]\nname = \"app\"\n[lib]\npath = \"code\"\n";
    assert_eq!(
        read("lib-missing", &[("eml.toml", text)]).unwrap_err(),
        "error: `app/eml.toml`: `lib.path` names `app/code/`, which is not a directory"
    );
    assert_eq!(
        read("lib-file", &[("eml.toml", text), ("code", "")]).unwrap_err(),
        "error: `app/eml.toml`: `lib.path` names `app/code/`, which is not a directory"
    );
    // 既定と同じ`src`でも、書いたならディレクトリがなければならない
    assert_eq!(
        read(
            "lib-src-written",
            &[(
                "eml.toml",
                "[package]\nname = \"app\"\n[lib]\npath = \"src\"\n"
            )]
        )
        .unwrap_err(),
        "error: `app/eml.toml`: `lib.path` names `app/src/`, which is not a directory"
    );
    // 既定の`src`がないのはライブラリのないパッケージで、読み手は断らない
    let manifest = read(
        "lib-default",
        &[("eml.toml", "[package]\nname = \"app\"\n")],
    )
    .unwrap();
    assert_eq!(manifest.lib_path, None);
}

#[test]
fn manifest_dependency_key_is_not_the_package_name() {
    assert_eq!(
        refusals(
            "own-name",
            &[
                "[package]\nname = \"app\"\n[dependencies]\napp = { path = \"../x\" }\n",
                "[package]\nname = \"app\"\n[dev-dependencies]\napp = { path = \"x\" }\n",
            ],
        ),
        [
            "error: `app/eml.toml`: the dependency key `app` is this package's own name",
            "error: `app/eml.toml`: the dependency key `app` is this package's own name",
        ]
    );
}

#[test]
fn manifest_key_is_not_in_both_tables() {
    assert_eq!(
        refusals(
            "both",
            &[
                "[package]\nname = \"app\"\n[dependencies]\nabi = { path = \"../abi\" }\n[dev-dependencies]\nabi = { path = \"../abi\" }\n"
            ],
        ),
        ["error: `app/eml.toml`: `abi` is both in `[dependencies]` and in `[dev-dependencies]`"]
    );
}

/// 一時のディレクトリに置いたファイルの木。落とすときに消す。
struct Tree(PathBuf);

impl Tree {
    fn new(label: &str, files: &[(&str, &str)]) -> Tree {
        Tree(temp_project(&format!("pkg-{label}"), files))
    }

    fn at(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `dir`を作業ディレクトリにして`eml`を流す。
fn eml(dir: &Path, args: &[&str]) -> Output {
    collect_within(
        Command::new(env!("CARGO_BIN_EXE_eml"))
            .args(args)
            .current_dir(dir),
        Duration::from_secs(30),
    )
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// 終了コードが`code`であることを確かめ、標準エラーを返す。
fn ends(output: Output, code: i32) -> String {
    let stderr = stderr(&output);
    assert_eq!(output.status.code(), Some(code), "stderr: {stderr}");
    stderr
}

/// 終了コード2で終わったことを確かめ、標準エラーの最初の行を返す。
fn refused(dir: &Path, args: &[&str]) -> String {
    let stderr = ends(eml(dir, args), 2);
    stderr.lines().next().unwrap_or_default().to_string()
}

/// 0で終わったことを確かめ、標準出力を返す。
fn succeeds(dir: &Path, args: &[&str]) -> String {
    let output = eml(dir, args);
    ends(output.clone(), 0);
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// 名前が`name`で、`rest`を後ろに続けたmanifest。
fn manifest(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\n{rest}")
}

const UTIL: &str = "pub twice : Int -> <Panic> Int\ntwice x = x + x\n";

const MAIN: &str =
    "import dep.Util\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (Util.twice 4))\n";

const SINGLE: &str = "main : Unit -> <IO> Unit\nmain () = println \"single\"\n";

/// 依存`dep`を持つパッケージ`app`。
fn with_dep(label: &str, extra: &[(&str, &str)]) -> Tree {
    let app = manifest("app", "[dependencies]\ndep = { path = \"../dep\" }\n");
    let dep = manifest("dep", "");
    let mut files = vec![
        ("app/eml.toml", app.as_str()),
        ("app/main.em", MAIN),
        ("dep/eml.toml", dep.as_str()),
        ("dep/src/Util.em", UTIL),
    ];
    files.extend_from_slice(extra);
    Tree::new(label, &files)
}

#[test]
fn check_reads_a_dependency_module() {
    let tree = with_dep(
        "check-dep",
        &[(
            "dep/src/Util.em",
            "pub twice : Int -> <Panic> Int\ntwice x = x + True\n",
        )],
    );
    let stderr = ends(eml(&tree.at("app"), &["check", "main.em"]), 1);
    assert!(stderr.contains("../dep/src/Util.em:2:"), "{stderr}");
}

#[test]
fn run_reads_a_dependency_module() {
    let tree = with_dep("run-dep", &[]);
    assert_eq!(succeeds(&tree.at("app"), &["run", "main.em"]), "8\n");
}

/// 断った`data`を使うモジュールの`eml run`は、宣言したモジュールのE1070だけを報告し、実行しない
/// (docs/spec/types.mdの「領域の型引数」)。
#[test]
fn run_stops_at_a_refused_data_of_another_module() {
    let tree = Tree::new(
        "region-data",
        &[
            (
                "A.em",
                "import std.Arena (Heap)\n\npub data Job = forall h. Job (Unit -> <Heap h> Int)\n",
            ),
            (
                "main.em",
                "import A (Job (..))\n\nfire : Job -> Int\nfire (Job f) = 1\n\nmain : Unit -> <IO> Unit\nmain () = println (show (fire (Job (fn () -> 1))))\n",
            ),
        ],
    );
    let output = eml(&tree.at("."), &["run", "--manifest", "none", "main.em"]);
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = ends(output, 1);
    assert_eq!(stderr.matches("error[").count(), 1, "{stderr}");
    assert!(stderr.contains("error[E1070]"), "{stderr}");
    assert!(stderr.contains("A.em:3:"), "{stderr}");
}

#[test]
fn library_check_reports_errors_in_unimported_modules() {
    let app = manifest("app", "");
    let tree = Tree::new(
        "lib-errors",
        &[
            ("eml.toml", &app),
            ("main.em", SINGLE),
            ("src/A.em", "pub a : Int\na = 1\n"),
            ("src/B/C.em", "pub c : Int\nc = True\n"),
        ],
    );
    let stderr = ends(eml(&tree.0, &["check", "--manifest", "eml.toml"]), 1);
    assert!(stderr.contains("src/B/C.em:2:"), "{stderr}");
}

#[test]
fn library_check_needs_no_main() {
    let app = manifest("app", "");
    let tree = Tree::new(
        "lib-no-main",
        &[("eml.toml", &app), ("src/A.em", "pub a : Int\na = 1\n")],
    );
    let output = eml(&tree.0, &["check", "--manifest", "eml.toml"]);
    assert_eq!(ends(output.clone(), 0), "");
    assert!(output.stdout.is_empty());
}

#[test]
fn two_dependencies_with_one_module_path() {
    let app = manifest(
        "app",
        "[dependencies]\na = { path = \"a\" }\nb = { path = \"b\" }\n",
    );
    let (a, b) = (manifest("a", ""), manifest("b", ""));
    const VEC: &str = "pub data Vec = | Vec Int\n";
    const MAIN: &str = "import a.Base.Vec as A\nimport b.Base.Vec as B\n\nwrong : A.Vec\nwrong = B.Vec 1\n\nmain : Unit -> Unit\nmain () = ()\n";
    let tree = Tree::new(
        "two-paths",
        &[
            ("eml.toml", &app),
            ("main.em", MAIN),
            ("a/eml.toml", &a),
            ("a/src/Base/Vec.em", VEC),
            ("b/eml.toml", &b),
            ("b/src/Base/Vec.em", VEC),
        ],
    );
    let stderr = ends(eml(&tree.0, &["check", "main.em"]), 1);
    assert!(
        stderr.contains("expected `a.Base.Vec.Vec`, found `b.Base.Vec.Vec`"),
        "{stderr}"
    );
}

#[test]
fn a_manifest_in_the_working_directory_is_not_used() {
    let tree = Tree::new(
        "cwd",
        &[
            ("work/eml.toml", "not a manifest"),
            ("single/main.em", SINGLE),
        ],
    );
    assert_eq!(
        succeeds(&tree.at("work"), &["run", "../single/main.em"]),
        "single\n"
    );
}

#[test]
fn a_wrongly_cased_manifest_is_not_a_manifest() {
    let tree = Tree::new(
        "cased",
        &[("Eml.toml", "not a manifest"), ("main.em", SINGLE)],
    );
    assert_eq!(succeeds(&tree.0, &["run", "main.em"]), "single\n");
}

#[test]
fn an_unrelated_eml_toml_directory_is_ignored() {
    // 名前が`eml.toml`のディレクトリはmanifestでない
    let tree = Tree::new(
        "toml-dir",
        &[("eml.toml/note", ""), ("app/main.em", SINGLE)],
    );
    assert_eq!(succeeds(&tree.0, &["run", "app/main.em"]), "single\n");
}

#[test]
fn manifest_none_forces_single_file() {
    let app = manifest("app", "");
    let tree = Tree::new("none", &[("eml.toml", &app), ("other/main.em", SINGLE)]);
    refused(&tree.0, &["run", "other/main.em"]);
    assert_eq!(
        succeeds(&tree.0, &["run", "--manifest", "none", "other/main.em"]),
        "single\n"
    );
}

#[test]
fn an_entry_outside_the_targets_is_refused() {
    let app = manifest("app", "");
    let tree = Tree::new(
        "outside",
        &[
            ("app/eml.toml", &app),
            ("app/other/main.em", SINGLE),
            ("app/src/Tool.em", SINGLE),
            ("elsewhere/main.em", SINGLE),
        ],
    );
    assert_eq!(
        refused(&tree.0, &["check", "app/other/main.em"]),
        "error: `app/other/main.em` is not an entry of the package `app` (`app/eml.toml`): an entry lies directly in `app/`, under `app/tests/`, `app/examples/` or `app/benches/`, or is a file of `app/src/` that is not a module; pass `--manifest none` to use it as a single file"
    );
    assert_eq!(
        refused(&tree.0, &["check", "app/src/Tool.em"]),
        "error: `app/src/Tool.em` is not an entry of the package `app` (`app/eml.toml`): it is the module `Tool` of the library; pass `--manifest none` to use it as a single file"
    );
    assert_eq!(
        refused(
            &tree.0,
            &["check", "--manifest", "app/eml.toml", "elsewhere/main.em"]
        ),
        "error: `elsewhere/main.em` is not an entry of the package `app` (`app/eml.toml`): it is not inside `app/`; pass `--manifest none` to use it as a single file"
    );
}

#[test]
fn an_entry_beside_a_nested_library_is_refused() {
    let app = manifest("app", "[lib]\npath = \"code/lib\"\n");
    let tree = Tree::new(
        "nested-lib",
        &[
            ("eml.toml", &app),
            ("code/lib/A.em", "pub a : Int\na = 1\n"),
            ("code/main.em", SINGLE),
        ],
    );
    assert_eq!(
        refused(&tree.0, &["check", "code/main.em"]),
        "error: `code/main.em` is not an entry of the package `app` (`eml.toml`): an entry lies directly in `./`, under `tests/`, `examples/` or `benches/`, or is a file of `code/lib/` that is not a module; pass `--manifest none` to use it as a single file"
    );
}

/// テストだけの依存`testing`を持つパッケージ`app`。`helper`は`testing/src/Gen.em`の本文、`testing`は補助のmanifestの
/// 後ろに続けるものである。
fn with_helper(label: &str, testing: &str, helper: &str, extra: &[(&str, &str)]) -> Tree {
    let app = manifest(
        "app",
        "[dev-dependencies]\ntesting = { path = \"testing\" }\n",
    );
    let testing = manifest("testing", testing);
    let mut files = vec![
        ("eml.toml", app.as_str()),
        ("testing/eml.toml", testing.as_str()),
        ("testing/src/Gen.em", helper),
    ];
    files.extend_from_slice(extra);
    Tree::new(label, &files)
}

const GEN: &str = "pub seed : Int\nseed = 7\n";

#[test]
fn a_test_entry_sees_dev_dependencies() {
    const TEST: &str =
        "import testing.Gen\n\nmain : Unit -> <IO> Unit\nmain () = println (show Gen.seed)\n";
    let tree = with_helper("dev-test", "", GEN, &[("tests/t.em", TEST)]);
    assert_eq!(succeeds(&tree.0, &["run", "tests/t.em"]), "7\n");
}

#[test]
fn a_library_module_does_not_see_dev_dependencies_from_a_test_entry() {
    const LIB: &str = "import testing.Gen\n\npub seed : Int\nseed = Gen.seed\n";
    const TEST: &str =
        "import Lib\n\nmain : Unit -> <IO> Unit\nmain () = println (show Lib.seed)\n";
    let tree = with_helper(
        "dev-lib",
        "",
        GEN,
        &[("src/Lib.em", LIB), ("tests/t.em", TEST)],
    );
    let stderr = ends(eml(&tree.0, &["check", "tests/t.em"]), 1);
    assert_eq!(stderr.matches("[E1064]").count(), 1, "{stderr}");
}

#[test]
fn a_helper_may_depend_on_the_package_under_test() {
    const LIB: &str = "pub base : Int\nbase = 5\n";
    const HELPER: &str = "import app.Lib\n\npub seed : Int\nseed = Lib.base\n";
    const TEST: &str = "import Lib\nimport testing.Gen\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (Gen.seed + Lib.base))\n";
    let tree = with_helper(
        "dev-cycle",
        "[dependencies]\napp = { path = \"..\" }\n",
        HELPER,
        &[("src/Lib.em", LIB), ("tests/t.em", TEST)],
    );
    assert_eq!(succeeds(&tree.0, &["run", "tests/t.em"]), "10\n");
}

#[test]
fn a_broken_dev_dependency_fails_a_production_run() {
    let app = manifest(
        "app",
        "[dev-dependencies]\ntesting = { path = \"testing\" }\n",
    );
    let tree = Tree::new("dev-broken", &[("eml.toml", &app), ("main.em", SINGLE)]);
    assert_eq!(
        refused(&tree.0, &["run", "main.em"]),
        "error: `eml.toml`: the dependency `testing` at `testing/` does not exist"
    );
}

#[test]
fn a_dependency_reached_twice_is_one_package() {
    let app = manifest(
        "app",
        "[dependencies]\ndep = { path = \"../dep\" }\nmid = { path = \"../mid\" }\n",
    );
    let mid = manifest("mid", "[dependencies]\ndep = { path = \"../x/../dep\" }\n");
    let dep = manifest("dep", "");
    const BOX: &str = "pub data Box = | Box Int\n\npub unbox : Box -> Int\nunbox b = match b with\n  | Box n -> n\n";
    const M: &str = "import dep.Util\n\npub boxed : Util.Box\nboxed = Util.Box 3\n";
    const MAIN: &str = "import dep.Util\nimport mid.M\n\nmain : Unit -> <IO> Unit\nmain () = println (show (Util.unbox M.boxed))\n";
    let tree = Tree::new(
        "twice",
        &[
            ("app/eml.toml", &app),
            ("app/main.em", MAIN),
            ("mid/eml.toml", &mid),
            ("mid/src/M.em", M),
            ("dep/eml.toml", &dep),
            ("dep/src/Util.em", BOX),
        ],
    );
    assert_eq!(succeeds(&tree.at("app"), &["run", "main.em"]), "3\n");
}

#[test]
fn two_packages_with_one_name_are_refused() {
    let app = manifest(
        "app",
        "[dependencies]\na = { path = \"one\", package = \"x\" }\nb = { path = \"two\", package = \"x\" }\n",
    );
    let x = manifest("x", "");
    let tree = Tree::new(
        "same-name",
        &[
            ("eml.toml", &app),
            ("main.em", SINGLE),
            ("one/eml.toml", &x),
            ("one/src/A.em", ""),
            ("two/eml.toml", &x),
            ("two/src/A.em", ""),
        ],
    );
    assert_eq!(
        refused(&tree.0, &["check", "main.em"]),
        "error: two packages are named `x`: `one/` and `two/`"
    );
}

#[test]
fn a_dependency_cycle_is_refused() {
    let app = manifest("app", "[dependencies]\na = { path = \"a\" }\n");
    let a = manifest("a", "[dependencies]\nb = { path = \"../b\" }\n");
    let b = manifest("b", "[dependencies]\na = { path = \"../a\" }\n");
    let tree = Tree::new(
        "cycle",
        &[
            ("eml.toml", &app),
            ("main.em", SINGLE),
            ("a/eml.toml", &a),
            ("a/src/A.em", ""),
            ("b/eml.toml", &b),
            ("b/src/B.em", ""),
        ],
    );
    assert_eq!(
        refused(&tree.0, &["check", "main.em"]),
        "error: the dependencies form a cycle: `a` -> `b` -> `a`"
    );
}

#[test]
fn core_and_std_are_reserved_keys() {
    for key in ["core", "std"] {
        let app = manifest(
            "app",
            &format!("[dependencies]\n{key} = {{ path = \"x\" }}\n"),
        );
        let tree = Tree::new(
            &format!("reserved-{key}"),
            &[("eml.toml", &app), ("main.em", SINGLE)],
        );
        assert_eq!(
            refused(&tree.0, &["check", "main.em"]),
            format!(
                "error: `eml.toml`: the dependency key `{key}` is reserved; `core` and `std` are always available"
            )
        );
    }
}

#[test]
fn manifest_that_cannot_be_found_is_refused() {
    // S-1。OSの誤りの文はOSごとに違うので、同じパスを読んだ誤りから作る
    let tree = Tree::new("s1", &[("main.em", SINGLE)]);
    let error = fs::metadata(tree.at("nope/eml.toml")).unwrap_err();
    assert_eq!(
        refused(
            &tree.0,
            &["check", "--manifest", "nope/eml.toml", "main.em"]
        ),
        format!("error: cannot read the manifest `nope/eml.toml`: {error}")
    );
}

#[test]
fn manifest_path_must_name_eml_toml() {
    // S-2
    let tree = Tree::new("s2", &[("main.em", SINGLE), ("dir/eml.toml/x", "")]);
    assert_eq!(
        refused(&tree.0, &["check", "--manifest", "main.em", "main.em"]),
        "error: `main.em` is not a manifest; `--manifest` takes the path of a file named `eml.toml`, or `none`"
    );
    assert_eq!(
        refused(&tree.0, &["check", "--manifest", "dir/eml.toml"]),
        "error: `dir/eml.toml` is not a manifest; `--manifest` takes the path of a file named `eml.toml`, or `none`"
    );
}

#[test]
fn written_paths_must_match_the_case_on_disk() {
    // S-3の3つの書いた所: `--manifest`、依存の`path`、`lib.path`
    let app = manifest("app", "");
    let wrong_dep = manifest("app", "[dev-dependencies]\ndep = { path = \"../Dep\" }\n");
    let wrong_lib = manifest("lib", "[lib]\npath = \"Code\"\n");
    let dep = manifest("dep", "");
    let tree = Tree::new(
        "s3",
        &[
            ("app/eml.toml", &app),
            ("app/main.em", SINGLE),
            ("deps/eml.toml", &wrong_dep),
            ("deps/main.em", SINGLE),
            ("dep/eml.toml", &dep),
            ("dep/src/A.em", ""),
            ("lib/eml.toml", &wrong_lib),
            ("lib/code/A.em", ""),
        ],
    );
    assert_eq!(
        refused(
            &tree.0,
            &["check", "--manifest", "App/eml.toml", "app/main.em"]
        ),
        "error: `--manifest`: `App` does not match `app` on disk; paths match the case of file names exactly"
    );
    assert_eq!(
        refused(&tree.0, &["check", "deps/main.em"]),
        "error: `deps/eml.toml`: `dev-dependencies.dep.path`: `Dep` does not match `dep` on disk; paths match the case of file names exactly"
    );
    assert_eq!(
        refused(&tree.0, &["check", "--manifest", "lib/eml.toml"]),
        "error: `lib/eml.toml`: `lib.path`: `Code` does not match `code` on disk; paths match the case of file names exactly"
    );
}

#[test]
fn check_without_a_file_needs_a_manifest_path() {
    // S-4
    let tree = Tree::new("s4", &[("main.em", SINGLE)]);
    assert_eq!(
        refused(&tree.0, &["check", "--manifest", "none"]),
        "error: `eml check` without a FILE needs `--manifest PATH`"
    );
}

#[test]
fn two_keys_reaching_one_package_are_refused() {
    // S-18
    let tree = with_dep(
        "s18",
        &[(
            "app/eml.toml",
            "[package]\nname = \"app\"\n[dependencies]\ndep = { path = \"../dep\" }\nother = { path = \"../dep\", package = \"dep\" }\n",
        )],
    );
    assert_eq!(
        refused(&tree.at("app"), &["check", "main.em"]),
        "error: `eml.toml`: `dep` and `other` reach the same package `dep`"
    );
}

#[test]
fn a_dependency_must_exist_and_have_a_manifest() {
    // S-19
    let app = manifest("app", "[dependencies]\ndep = { path = \"../dep\" }\n");
    let tree = Tree::new("s19", &[("app/eml.toml", &app), ("app/main.em", SINGLE)]);
    assert_eq!(
        refused(&tree.at("app"), &["check", "main.em"]),
        "error: `eml.toml`: the dependency `dep` at `../dep/` does not exist"
    );
    fs::create_dir_all(tree.at("dep/src")).unwrap();
    assert_eq!(
        refused(&tree.at("app"), &["check", "main.em"]),
        "error: `eml.toml`: the dependency `dep` at `../dep/` has no `eml.toml`"
    );
}

#[test]
fn a_dependency_key_must_match_the_package_name() {
    // S-20
    let tree = with_dep(
        "s20",
        &[(
            "app/eml.toml",
            "[package]\nname = \"app\"\n[dependencies]\nutil = { path = \"../dep\" }\n",
        )],
    );
    assert_eq!(
        refused(&tree.at("app"), &["check", "main.em"]),
        "error: `eml.toml`: the dependency `util` at `../dep/` is the package `dep`; write `util = { path = \"../dep\", package = \"dep\" }` to use another key"
    );
    fs::write(
        tree.at("app/eml.toml"),
        "[package]\nname = \"app\"\n[dependencies]\nutil = { path = \"../dep\", package = \"tools\" }\n",
    )
    .unwrap();
    assert_eq!(
        refused(&tree.at("app"), &["check", "main.em"]),
        "error: `eml.toml`: `dependencies.util.package` is `tools`, but the package at `../dep/` is named `dep`"
    );
}

#[test]
fn a_package_cannot_depend_on_itself() {
    // S-21
    let app = manifest(
        "app",
        "[dependencies]\nme = { path = \".\", package = \"app\" }\n",
    );
    let tree = Tree::new("s21", &[("eml.toml", &app), ("main.em", SINGLE)]);
    assert_eq!(
        refused(&tree.0, &["check", "main.em"]),
        "error: `eml.toml`: the dependency `me` is this package itself"
    );
}

#[test]
fn a_dependency_needs_a_library() {
    // S-22
    let tree = with_dep("s22", &[]);
    fs::remove_dir_all(tree.at("dep/src")).unwrap();
    assert_eq!(
        refused(&tree.at("app"), &["check", "main.em"]),
        "error: `eml.toml`: the dependency `dep` has no library: `../dep/src/` does not exist"
    );
}

#[test]
fn library_check_needs_a_library() {
    // S-26
    let app = manifest("app", "");
    let tree = Tree::new("s26", &[("eml.toml", &app), ("main.em", SINGLE)]);
    assert_eq!(
        refused(&tree.0, &["check", "--manifest", "eml.toml"]),
        "error: the package `app` (`eml.toml`) has no library: `src/` does not exist"
    );
}

#[test]
fn library_check_refuses_an_unreadable_module() {
    // S-27
    let app = manifest("app", "");
    let tree = Tree::new("s27", &[("eml.toml", &app)]);
    fs::create_dir_all(tree.at("src/A")).unwrap();
    fs::write(tree.at("src/A/B.em"), [0xff, 0xfe]).unwrap();
    assert_eq!(
        refused(&tree.0, &["check", "--manifest", "eml.toml"]),
        "error: cannot read `src/A/B.em`: not valid UTF-8"
    );
}

#[cfg(unix)]
#[test]
fn library_check_refuses_a_directory_loop() {
    // S-28
    let app = manifest("app", "");
    let tree = Tree::new("s28", &[("eml.toml", &app), ("src/A/B.em", "")]);
    std::os::unix::fs::symlink("..", tree.at("src/A/Loop")).unwrap();
    assert_eq!(
        refused(&tree.0, &["check", "--manifest", "eml.toml"]),
        "error: `src/A/Loop/` leads back to `src/`; the library's directories form a loop"
    );
}

/// `sqrt`をCのライブラリから宣言するモジュール (`tests/ui/run/ffi/libm_sqrt.em`と同じ`link`の行)。
const LIBM: &str = "link on linux \"libm.so.6\"\nlink on macos \"m\"\nlink on windows \"ucrtbase\"\n\npub extern \"C\" pure sqrt : Float -> Float\npub extern \"C\" pure cbrt : Float -> Float\n";

const CALLS_LIBM: &str = "import std.Float\nimport cm.Libm\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (Float.truncate (Libm.sqrt 9.0)))\n";

/// `unsafe`の許しを`grant`で与えた依存`cm`を持つパッケージ`app`。
fn with_libm(label: &str, grant: &str) -> Tree {
    let app = manifest(
        "app",
        &format!("[dependencies]\ncm = {{ path = \"../cm\"{grant} }}\n"),
    );
    let cm = manifest("cm", "");
    Tree::new(
        label,
        &[
            ("app/eml.toml", &app),
            ("app/main.em", CALLS_LIBM),
            ("cm/eml.toml", &cm),
            ("cm/src/Libm.em", LIBM),
        ],
    )
}

#[test]
fn a_dependency_without_the_grant_cannot_declare_c_functions() {
    let tree = with_libm("ungranted", "");
    let stderr = ends(eml(&tree.at("app"), &["check", "main.em"]), 1);
    assert_eq!(stderr.matches("[E1065]").count(), 1, "{stderr}");
    assert!(stderr.contains("../cm/src/Libm.em:1:1"), "{stderr}");
}

#[test]
fn a_granted_dependency_calls_a_c_function() {
    let tree = with_libm("granted", ", unsafe = true");
    assert_eq!(succeeds(&tree.at("app"), &["run", "main.em"]), "3\n");
}

#[test]
fn a_grant_in_a_dependency_manifest_does_not_reach_further() {
    let app = manifest(
        "app",
        "[dependencies]\nb = { path = \"../b\", unsafe = true }\n",
    );
    let b = manifest(
        "b",
        "[dependencies]\nc = { path = \"../c\", unsafe = true }\n",
    );
    let c = manifest("c", "");
    const B: &str = "import c.Libm\n\npub root : Float -> Float\nroot x = Libm.sqrt x\n";
    const MAIN: &str = "import std.Float\nimport b.B\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (Float.truncate (B.root 9.0)))\n";
    let tree = Tree::new(
        "further",
        &[
            ("app/eml.toml", &app),
            ("app/main.em", MAIN),
            ("b/eml.toml", &b),
            ("b/src/B.em", B),
            ("c/eml.toml", &c),
            ("c/src/Libm.em", LIBM),
        ],
    );
    let stderr = ends(eml(&tree.at("app"), &["check", "main.em"]), 1);
    assert_eq!(stderr.matches("[E1065]").count(), 1, "{stderr}");
    assert!(stderr.contains("the package `c`"), "{stderr}");
}

#[test]
fn a_grant_on_a_dev_dependency_holds() {
    let app = manifest(
        "app",
        "[dev-dependencies]\ncm = { path = \"../cm\", unsafe = true }\n",
    );
    let cm = manifest("cm", "");
    let tree = Tree::new(
        "dev-grant",
        &[
            ("app/eml.toml", &app),
            ("app/main.em", SINGLE),
            ("app/tests/t.em", CALLS_LIBM),
            ("cm/eml.toml", &cm),
            ("cm/src/Libm.em", LIBM),
        ],
    );
    assert_eq!(succeeds(&tree.at("app"), &["run", "tests/t.em"]), "3\n");
    assert_eq!(succeeds(&tree.at("app"), &["check", "main.em"]), "");
}

#[test]
fn a_helper_does_not_hold_the_permission_of_the_package_under_test() {
    const LIB: &str = "link on linux \"libm.so.6\"\nlink on macos \"m\"\nlink on windows \"ucrtbase\"\n\npub extern \"C\" pure sqrt : Float -> Float\n";
    const HELPER: &str = "import app.Lib\n\npub extern \"C\" pure cbrt : Float -> Float\n\npub root : Float -> Float\nroot x = Lib.sqrt x\n";
    const TEST: &str = "import std.Float\nimport testing.Gen\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (Float.truncate (Gen.root 9.0)))\n";
    let tree = with_helper(
        "helper-grant",
        "[dependencies]\napp = { path = \"..\" }\n",
        HELPER,
        &[("src/Lib.em", LIB), ("tests/t.em", TEST)],
    );
    let stderr = ends(eml(&tree.0, &["check", "tests/t.em"]), 1);
    assert_eq!(stderr.matches("E1065").count(), 1, "{stderr}");
    assert!(stderr.contains("testing/src/Gen.em"), "{stderr}");
}

#[test]
fn a_non_boolean_unsafe_in_a_dependency_manifest_is_refused() {
    let app = manifest("app", "[dependencies]\nb = { path = \"../b\" }\n");
    let b = manifest(
        "b",
        "[dependencies]\nc = { path = \"../c\", unsafe = \"yes\" }\n",
    );
    let tree = Tree::new(
        "unsafe-yes",
        &[
            ("app/eml.toml", &app),
            ("app/main.em", SINGLE),
            ("b/eml.toml", &b),
            ("b/src/B.em", ""),
        ],
    );
    assert_eq!(
        refused(&tree.at("app"), &["check", "main.em"]),
        "error: `../b/eml.toml`: `dependencies.c.unsafe` must be a boolean"
    );
}

/// `dir`を作業ディレクトリにして`eml repl`を流し、`input`を標準入力から読ませる。標準入力はファイルなので、行は
/// `rustyline`を通らず、プロンプトも書かれない。
fn repl(tree: &Tree, dir: &str, args: &[&str], input: &str) -> Output {
    let stdin = tree.at("stdin.txt");
    fs::write(&stdin, input).unwrap();
    collect_within(
        Command::new(env!("CARGO_BIN_EXE_eml"))
            .arg("repl")
            .args(args)
            .current_dir(tree.at(dir))
            .stdin(fs::File::open(&stdin).unwrap()),
        Duration::from_secs(30),
    )
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn repl_reads_a_dependency_module() {
    let tree = with_dep("repl-dep", &[]);
    // `--manifest`の空のセッションでも、エントリから探したパッケージのファイルのセッションでも、入力は依存を読む
    for args in [&["--manifest", "eml.toml"][..], &["main.em"]] {
        let output = repl(&tree, "app", args, "import dep.Util\nUtil.twice 4\n");
        let stderr = ends(output.clone(), 0);
        assert_eq!(stdout(&output), "8\n", "{args:?}: {stderr}");
        assert_eq!(stderr, "", "{args:?}");
    }
}

/// 標準入力をパイプにした`eml repl`。入力を書き、出力を待ってから、ファイルを書き換えて次の入力を書ける。
struct LiveRepl {
    child: Guard,
    stdin: Option<ChildStdin>,
    stdout: Arc<Mutex<Vec<u8>>>,
    stderr: Arc<Mutex<Vec<u8>>>,
}

impl LiveRepl {
    fn start(tree: &Tree, dir: &str, args: &[&str]) -> LiveRepl {
        let mut child = Guard::spawn(
            Command::new(env!("CARGO_BIN_EXE_eml"))
                .arg("repl")
                .args(args)
                .current_dir(tree.at(dir))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        );
        let stdin = child.0.stdin.take();
        let (stdout, _) = drain(child.0.stdout.take().unwrap());
        let (stderr, _) = drain(child.0.stderr.take().unwrap());
        LiveRepl {
            child,
            stdin,
            stdout,
            stderr,
        }
    }

    fn send(&mut self, text: &str) {
        self.stdin
            .as_mut()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    /// 標準出力が`expected`になるまで待つ。
    fn wait_for(&self, expected: &str) {
        let start = Instant::now();
        while *self.stdout.lock().unwrap() != expected.as_bytes() {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "stdout: {}\nstderr: {}",
                String::from_utf8_lossy(&self.stdout.lock().unwrap()),
                String::from_utf8_lossy(&self.stderr.lock().unwrap())
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// 標準入力を閉じ、EOFで0で終わったことを確かめて、標準出力と標準エラーを返す。
    fn finish(mut self) -> (String, String) {
        drop(self.stdin.take());
        let status = self.child.wait_for(Duration::from_secs(30));
        // 読み手が残りを読み終えるのを待つ
        thread::sleep(Duration::from_millis(20));
        let take = |bytes: &Arc<Mutex<Vec<u8>>>| {
            String::from_utf8_lossy(&bytes.lock().unwrap()).into_owned()
        };
        let (stdout, stderr) = (take(&self.stdout), take(&self.stderr));
        assert_eq!(status.and_then(|status| status.code()), Some(0), "{stderr}");
        (stdout, stderr)
    }
}

#[test]
fn repl_load_with_a_manifest_error_keeps_the_session() {
    const BROKEN: &str = "[package]\nname = 1\n";
    let tree = with_dep(
        "repl-broken",
        &[("app/broken/eml.toml", BROKEN), ("app/broken/x.em", SINGLE)],
    );
    let mut live = LiveRepl::start(&tree, "app", &["main.em"]);
    // パッケージの誤りの`:load`は`k`を残し、覚えたファイルも`main.em`のままにする
    live.send("let k = 5\n:load broken/x.em\nk\n");
    live.wait_for("5\n");
    // `:reload`の間のパッケージの誤りも`k`を残す
    let good = fs::read_to_string(tree.at("app/eml.toml")).unwrap();
    fs::write(tree.at("app/eml.toml"), BROKEN).unwrap();
    live.send(":reload\nk\n");
    live.wait_for("5\n5\n");
    // 直した後の`:reload`は`main.em`を読み直すので、`k`は消える
    fs::write(tree.at("app/eml.toml"), good).unwrap();
    live.send(":reload\nk\n");
    let (stdout, stderr) = live.finish();
    assert_eq!(stdout, "5\n5\n", "{stderr}");
    let errors: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("error: "))
        .collect();
    assert_eq!(
        errors,
        [
            "error: `broken/eml.toml`: `package.name` must be a string",
            "error: `eml.toml`: `package.name` must be a string",
        ],
        "{stderr}"
    );
    assert_eq!(stderr.matches("[E1001]").count(), 1, "{stderr}");
}

#[test]
fn repl_bare_load_with_a_manifest_error_changes_nothing() {
    let tree = with_dep("repl-bare", &[]);
    let mut live = LiveRepl::start(&tree, "app", &["--manifest", "eml.toml"]);
    live.send("import dep.Util\nlet k = Util.twice 3\nk\n");
    live.wait_for("6\n");
    let good = fs::read_to_string(tree.at("app/eml.toml")).unwrap();
    fs::write(tree.at("app/eml.toml"), "[package]\n").unwrap();
    live.send(":load\nk\n");
    live.wait_for("6\n6\n");
    // 直した後の引数のない`:load`は、空のセッションを作る
    fs::write(tree.at("app/eml.toml"), good).unwrap();
    live.send(":load\nk\n");
    let (stdout, stderr) = live.finish();
    assert_eq!(stdout, "6\n6\n", "{stderr}");
    assert_eq!(
        stderr.lines().next().unwrap_or_default(),
        "error: `eml.toml`: missing field `package.name`",
        "{stderr}"
    );
    assert_eq!(stderr.matches("[E1001]").count(), 1, "{stderr}");
}

#[test]
fn repl_start_up_package_errors_are_usage_errors() {
    let tree = with_dep(
        "repl-start",
        &[
            ("app/broken/eml.toml", "[package]\nname = 1\n"),
            ("app/broken/x.em", SINGLE),
        ],
    );
    for (args, first) in [
        (
            &["broken/x.em"][..],
            "error: `broken/eml.toml`: `package.name` must be a string",
        ),
        (
            &["--manifest", "broken/eml.toml"],
            "error: `broken/eml.toml`: `package.name` must be a string",
        ),
    ] {
        let output = repl(&tree, "app", args, "1\n");
        let stderr = ends(output.clone(), 2);
        assert_eq!(stderr.lines().next().unwrap_or_default(), first, "{args:?}");
        assert_eq!(stdout(&output), "", "{args:?}");
    }
}

#[test]
fn repl_load_outside_the_package_suggests_a_restart() {
    let tree = with_dep("repl-outside", &[("other/o.em", SINGLE)]);
    let output = repl(
        &tree,
        "app",
        &["--manifest", "eml.toml"],
        ":load ../other/o.em\n",
    );
    let stderr = ends(output, 0);
    assert_eq!(
        stderr.lines().next().unwrap_or_default(),
        "error: `../other/o.em` is not an entry of the package `app` (`eml.toml`): it is not inside `./`; start `eml repl` with `--manifest none` to load it as a single file"
    );
}

#[test]
fn repl_test_file_sees_dev_dependencies() {
    const TEST: &str =
        "import testing.Gen\n\nmain : Unit -> <IO> Unit\nmain () = println (show Gen.seed)\n";
    let tree = with_helper(
        "repl-dev",
        "",
        GEN,
        &[
            ("testing/src/More.em", "pub more : Int\nmore = 8\n"),
            ("tests/t.em", TEST),
            ("main.em", SINGLE),
        ],
    );
    // テストのエントリのセッションでは後の入力もテストだけの依存をimportでき、ほかのファイルのセッションではできない
    let output = repl(
        &tree,
        ".",
        &["tests/t.em"],
        "Gen.seed\nimport testing.More\nMore.more\n:load main.em\nimport testing.Gen\n",
    );
    let stderr = ends(output.clone(), 0);
    assert_eq!(stdout(&output), "7\n8\n", "{stderr}");
    assert_eq!(stderr.matches("[E1064]").count(), 1, "{stderr}");
}

/// 大文字と小文字だけが違う名前が2つ以上あるときは、バイトの順で最も小さいものを示す(docs/spec/modules.mdの
/// 「モジュール」)。macOSとWindowsのファイルシステムは、そういう名前を1つのディレクトリに並べて置けない。
#[cfg(target_os = "linux")]
#[test]
fn the_smallest_differently_cased_name_is_reported() {
    // `Abc`のちょうどの名前を除く7つ。最も小さいのは、大文字を最も多く前に持つ`ABC`である
    let spellings = ["aBC", "abC", "AbC", "aBc", "abc", "ABc", "ABC"];
    let app = manifest("app", "");
    let mut files = vec![
        ("eml.toml", app.clone()),
        ("main.em", format!("import Abc\n\n{SINGLE}")),
    ];
    let paths: Vec<String> = spellings.iter().map(|s| format!("src/{s}.em")).collect();
    files.extend(paths.iter().map(|path| (path.as_str(), String::new())));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let tree = Tree::new("smallest-module", &files);
    let stderr = ends(eml(&tree.0, &["check", "main.em"]), 1);
    assert!(stderr.contains("`ABC.em`"), "{stderr}");

    let deps = manifest("app", "[dependencies]\ndep = { path = \"Dep\" }\n");
    let dirs: Vec<String> = ["deP", "dEp", "dEP", "DEp", "DeP", "dep", "DEP"]
        .iter()
        .map(|s| format!("{s}/eml.toml"))
        .collect();
    let mut files = vec![("eml.toml", deps.as_str()), ("main.em", SINGLE)];
    files.extend(dirs.iter().map(|path| (path.as_str(), "")));
    let tree = Tree::new("smallest-dir", &files);
    assert_eq!(
        refused(&tree.0, &["check", "main.em"]),
        "error: `eml.toml`: `dependencies.dep.path`: `Dep` does not match `DEP` on disk; paths match the case of file names exactly"
    );
}

/// 同じ名前の組が2つあるときは、番号の組がいちばん小さいものを報告する(docs/spec/modules.mdの「パッケージ」)。
/// 番号は依存のキーの順に振るので、`x`の組は(1, 4)、`y`の組は(2, 3)である。
#[test]
fn the_pair_of_equal_names_with_the_smallest_numbers_is_reported() {
    let app = manifest(
        "app",
        "[dependencies]\nk1 = { path = \"d1\", package = \"x\" }\nk2 = { path = \"d2\", package = \"y\" }\nk3 = { path = \"d3\", package = \"y\" }\nk4 = { path = \"d4\", package = \"x\" }\n",
    );
    let x = manifest("x", "");
    let y = manifest("y", "");
    let tree = Tree::new(
        "same-name-pairs",
        &[
            ("eml.toml", &app),
            ("main.em", SINGLE),
            ("d1/eml.toml", &x),
            ("d1/src/A.em", ""),
            ("d2/eml.toml", &y),
            ("d2/src/A.em", ""),
            ("d3/eml.toml", &y),
            ("d3/src/A.em", ""),
            ("d4/eml.toml", &x),
            ("d4/src/A.em", ""),
        ],
    );
    assert_eq!(
        refused(&tree.0, &["check", "main.em"]),
        "error: two packages are named `x`: `d1/` and `d4/`"
    );
}
