//! パッケージのテスト。`manifest_`のテストはmanifestの読み手を直接呼び、返った誤りを`error:`の行にした文を確かめる
//! (docs/spec/modules.mdの「manifest」)。

use std::collections::BTreeMap;
use std::fs;

use eml_cli::package::{DepEntry, Manifest};

use crate::common::temp_project;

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
