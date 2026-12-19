//! パッケージのテストの走らせ手。並べたパッケージごとに、テストのファイルを子の`eml run`で流し、ライブラリと
//! エントリを`eml check`にかける。並べ方とディスクの上のパッケージが合うことも確かめる
//! (docs/implementation/testing.mdの「パッケージのテスト」)。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use eml_cli::package::{MANIFEST, Manifest};

use crate::common::{Marks, collect_within, leading_marks, run_all, temp_project, workspace};

/// 並べたパッケージ。`groups`は組ごとの`tests/`の下のディレクトリで、`None`は`tests/`の直下の組`top`である。
struct Package {
    name: &'static str,
    dir: &'static str,
    flags: &'static [&'static str],
    groups: &'static [Option<&'static str>],
}

/// 組`top`はディレクトリを持たず、ほかの組は`tests/`の下のディレクトリを1つ名指す。
macro_rules! group_dir {
    (top) => {
        None
    };
    (top = $dir:literal) => {
        compile_error!("the group `top` is the files directly in `tests/` and names no directory")
    };
    ($group:ident = $dir:literal) => {
        Some($dir)
    };
}

/// `ignore [...]`が名指せるテスト。どのパッケージも`ignore []`のときは使われない。
#[allow(unused_macros)]
macro_rules! ignorable {
    (library) => {};
    (entries) => {};
}

/// `ignore [...]`に`$test`があれば、テストに`#[ignore]`を付ける。
macro_rules! package_test {
    ($test:ident [] $item:item) => {
        #[test]
        $item
    };
    (library [library $($rest:ident)*] $item:item) => {
        #[test]
        #[ignore = "slow for the 1 s rule; run with --run-ignored only"]
        $item
    };
    (entries [entries $($rest:ident)*] $item:item) => {
        #[test]
        #[ignore = "slow for the 1 s rule; run with --run-ignored only"]
        $item
    };
    ($test:ident [$other:ident $($rest:ident)*] $item:item) => {
        package_test!($test [$($rest)*] $item);
    };
}

/// パッケージを並べ、パッケージ`p`ごとに、組ごとの`runner::p::<組>::run`と`runner::p::<組>::ignored`、
/// `runner::p::library`、`runner::p::entries`を作る。
macro_rules! package_tests {
    ($(
        $name:ident = $dir:literal,
        flags [$($flag:literal),* $(,)?],
        groups [$($group:ident $(= $sub:literal)?),* $(,)?],
        ignore [$($ignored:ident),* $(,)?];
    )*) => {
        const PACKAGES: &[Package] = &[$(Package {
            name: stringify!($name),
            dir: $dir,
            flags: &[$($flag),*],
            groups: &[$(group_dir!($group $(= $sub)?)),*],
        }),*];

        $(
            mod $name {
                $(ignorable!($ignored);)*

                fn package() -> &'static super::Package {
                    super::PACKAGES
                        .iter()
                        .find(|package| package.name == stringify!($name))
                        .unwrap()
                }

                $(
                    mod $group {
                        const DIR: Option<&str> = group_dir!($group $(= $sub)?);

                        #[test]
                        fn run() {
                            super::super::run_group(super::package(), DIR, false);
                        }

                        #[test]
                        #[ignore = "marked -- ignore:; run with --run-ignored only"]
                        fn ignored() {
                            super::super::run_group(super::package(), DIR, true);
                        }
                    }
                )*

                package_test!(library [$($ignored)*] fn library() {
                    super::check_library(package());
                });

                package_test!(entries [$($ignored)*] fn entries() {
                    super::check_entries(package());
                });
            }
        )*
    };
}

// 検査モードで流すのは、通ったファイルのrunが普通に終わり、不変条件と漏れの検査がかかるためである。workerを2つに
// するのは、`par`の子をほかのworkerが実際に取れるようにするためである。出力はスケジュールによらない
package_tests! {
    bench_compiler = "bench/compiler", flags ["--debug-heap", "--workers", "2"], groups [top], ignore [];
}

/// 通ったテストのファイルが標準出力に書く最後の行`^test result: ok\. [0-9]+ passed; 0 failed$`の、数の前と後。
/// 約束を定めるのはdocs/spec/stdlib.mdの「`std.Test`」だけで、約束を変えるときはこの走らせ手も同じコミットで直す。
const PASSED: (&str, &str) = ("test result: ok. ", " passed; 0 failed");

fn passed(line: &str) -> bool {
    line.strip_prefix(PASSED.0)
        .and_then(|rest| rest.strip_suffix(PASSED.1))
        .is_some_and(|count| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()))
}

/// 1つのファイルを待つ上限。止まったことを見つけるためだけのもので、測った時間 (1つ0.5秒以下) の10倍より十分長い。
const LIMIT: Duration = Duration::from_secs(30);

fn package_dir(package: &Package) -> PathBuf {
    workspace().join(package.dir)
}

/// 組のファイルを流す。`ignored`が真なら`ignore:`の印のあるファイルを、偽なら印のないファイルを流す。
fn run_group(package: &Package, group: Option<&str>, ignored: bool) {
    let dir = package_dir(package);
    let (run, marked) = group_files(&dir, group, cfg!(windows));
    run_files(&dir, package.flags, if ignored { &marked } else { &run });
}

/// どのファイルも、パッケージのディレクトリで`eml run <flags> <相対パス>`として流し、終了コード0で、標準出力の
/// 最後の行がdocs/spec/stdlib.mdの「`std.Test`」の要約の行であることを確かめる。
fn run_files(dir: &Path, flags: &[&str], files: &[PathBuf]) {
    run_all(files, |path| {
        let output = collect_within(
            Command::new(env!("CARGO_BIN_EXE_eml"))
                .current_dir(dir)
                .arg("run")
                .args(flags)
                .arg(path.strip_prefix(dir).unwrap()),
            LIMIT,
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let last = stdout.lines().last().unwrap_or("");
        assert!(
            output.status.code() == Some(0) && passed(last),
            "{:?}\nstdout:\n{stdout}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    });
}

/// 組のファイルを、印のないものと`ignore:`の印のあるものに分け、それぞれパスの順に返す。`windows`が真なら、
/// `windows: skip`のファイルをどちらからも外す。パッケージのテストが読む印はこの2つだけで、ほかの印は誤りである。
fn group_files(dir: &Path, group: Option<&str>, windows: bool) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let tests = dir.join("tests");
    let mut files = Vec::new();
    match group {
        None => {
            for entry in fs::read_dir(&tests).unwrap() {
                let path = entry.unwrap().path();
                if path.is_file() && is_em(&path) {
                    files.push(path);
                }
            }
        }
        Some(sub) => walk(&tests.join(sub), &mut |path| {
            if is_em(path) {
                files.push(path.to_path_buf());
            }
        }),
    }
    files.sort();
    let (mut run, mut marked) = (Vec::new(), Vec::new());
    for path in files {
        let shown = path.display();
        let marks = leading_marks(&fs::read_to_string(&path).unwrap(), "--")
            .unwrap_or_else(|message| panic!("{shown}: {message}"));
        let (windows_skip, ignore) = (marks.windows_skip, marks.ignore.is_some());
        if (Marks {
            windows_skip: false,
            ignore: None,
            ..marks
        }) != Marks::default()
        {
            panic!("{shown}: only the ignore and windows marks are read in package tests");
        }
        if windows && windows_skip {
            continue;
        }
        if ignore { &mut marked } else { &mut run }.push(path);
    }
    (run, marked)
}

/// パッケージのディレクトリで`eml check --manifest eml.toml`がライブラリを検査し、何も書かずに0で終わることを確かめる。
fn check_library(package: &Package) {
    let output = collect_within(
        Command::new(env!("CARGO_BIN_EXE_eml"))
            .current_dir(package_dir(package))
            .args(["check", "--manifest", MANIFEST]),
        LIMIT,
    );
    assert!(
        output.status.code() == Some(0) && output.stdout.is_empty() && output.stderr.is_empty(),
        "{}: {:?}\nstdout:\n{}\nstderr:\n{}",
        package.dir,
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// `tests/`の外のどのエントリも、パッケージのディレクトリで`eml check <相対パス>`が何も書かずに0で終わることを
/// 確かめる。
fn check_entries(package: &Package) {
    check_entries_in(&package_dir(package));
}

fn check_entries_in(dir: &Path) {
    let entries: Vec<PathBuf> = programs(dir)
        .into_iter()
        .filter(|(_, role)| *role == Some(Role::Entry))
        .map(|(path, _)| path)
        .collect();
    run_all(&entries, |path| {
        let output = collect_within(
            Command::new(env!("CARGO_BIN_EXE_eml"))
                .current_dir(dir)
                .arg("check")
                .arg(path.strip_prefix(dir).unwrap()),
            LIMIT,
        );
        assert!(
            output.status.code() == Some(0) && output.stdout.is_empty() && output.stderr.is_empty(),
            "{:?}\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    });
}

/// パッケージの中の`.em`の役目 (docs/spec/modules.mdの「パッケージ」)。
#[derive(Debug, PartialEq)]
enum Role {
    Test,
    Entry,
    Module,
}

/// パッケージのディレクトリからの相対パス`relative`の役目。`library`はライブラリのディレクトリである。エントリを
/// 置ける場所の外にあり、ライブラリのモジュールでもない`.em`は`None`である。
fn role(relative: &str, library: &str) -> Option<Role> {
    if relative.starts_with("tests/") {
        return Some(Role::Test);
    }
    if !relative.contains('/')
        || relative.starts_with("examples/")
        || relative.starts_with("benches/")
    {
        return Some(Role::Entry);
    }
    let rest = relative.strip_prefix(&format!("{library}/"))?;
    Some(if is_module_file(rest) {
        Role::Module
    } else {
        Role::Entry
    })
}

/// 一番近いmanifestがパッケージのディレクトリ`dir`のものである`.em`を、役目と一緒にパスの順に返す。`eml.toml`を持つ
/// サブディレクトリはほかのパッケージなので入らない。
fn programs(dir: &Path) -> Vec<(PathBuf, Option<Role>)> {
    fn visit(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if path.is_dir() {
                if !skipped(&name) && !path.join(MANIFEST).is_file() {
                    visit(&path, out);
                }
            } else if is_em(&path) {
                out.push(path);
            }
        }
    }
    let library = Manifest::read(dir, "").unwrap().library().to_string();
    let mut files = Vec::new();
    visit(dir, &mut files);
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let role = role(&slashed(path.strip_prefix(dir).unwrap()), &library);
            (path, role)
        })
        .collect()
}

/// ライブラリのディレクトリからの相対パスが、どの要素もモジュールの名前 (`[A-Z][A-Za-z0-9_']*`) の`.em`か
/// (docs/spec/modules.mdの「パッケージ」)。
fn is_module_file(relative: &str) -> bool {
    relative.strip_suffix(".em").is_some_and(|stem| {
        stem.split('/').all(|segment| {
            let mut bytes = segment.bytes();
            bytes.next().is_some_and(|first| first.is_ascii_uppercase())
                && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'\'')
        })
    })
}

fn is_em(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "em")
}

fn slashed(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

/// リポジトリを歩くときに入らないディレクトリ。ビルドの出力、git、隠しディレクトリ、`nix build`の結果である。
fn skipped(name: &str) -> bool {
    name == "target" || name.starts_with('.') || name.starts_with("result")
}

/// `dir`の下のファイルを、入らないディレクトリを飛ばして再帰で訪ねる。ほかのパッケージのディレクトリにも入る。
fn walk(dir: &Path, visit: &mut impl FnMut(&Path)) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if !skipped(&name) {
                walk(&path, visit);
            }
        } else {
            visit(&path);
        }
    }
}

/// ディスクの上の組。`tests/`の直下に`.em`があれば`top`、次に`tests/`の各サブディレクトリをバイト順に並べる。
/// `tests/`は`.em`とディレクトリだけを持ち、どのサブディレクトリも`.em`を1つ以上持つ。
fn disk_groups(dir: &Path) -> Vec<Option<String>> {
    let tests = dir.join("tests");
    if !tests.exists() {
        return Vec::new();
    }
    let mut top = false;
    let mut subs = Vec::new();
    for entry in fs::read_dir(&tests).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            subs.push(path.file_name().unwrap().to_str().unwrap().to_string());
        } else {
            top = true;
        }
    }
    let mut any = false;
    walk(&tests, &mut |path| {
        assert!(
            is_em(path),
            "{}: tests/ holds only .em files and directories",
            path.display()
        );
        any = true;
    });
    subs.sort();
    for sub in &subs {
        let mut count = 0;
        walk(&tests.join(sub), &mut |_| count += 1);
        assert!(
            count > 0,
            "{}: the group {sub} has no .em file",
            dir.display()
        );
    }
    assert!(any, "{}: tests/ has no .em file", dir.display());
    top.then_some(None)
        .into_iter()
        .chain(subs.into_iter().map(Some))
        .collect()
}

#[test]
fn every_package_test_group_is_listed() {
    for package in PACKAGES {
        let listed: Vec<Option<String>> = package
            .groups
            .iter()
            .map(|group| group.map(str::to_string))
            .collect();
        assert_eq!(
            disk_groups(&package_dir(package)),
            listed,
            "{}: the groups on disk and the listed groups differ",
            package.dir
        );
    }
}

/// リポジトリの中の`eml.toml`を持つディレクトリを、ワークスペースからの相対パスで返す。
fn manifest_dirs() -> Vec<String> {
    let root = workspace();
    let mut dirs = Vec::new();
    walk(&root, &mut |path| {
        if path.file_name().is_some_and(|name| name == MANIFEST) {
            dirs.push(slashed(path.parent().unwrap().strip_prefix(&root).unwrap()));
        }
    });
    dirs.sort();
    dirs
}

#[test]
fn every_manifest_is_a_listed_package() {
    let mut listed: Vec<String> = PACKAGES.iter().map(|p| p.dir.to_string()).collect();
    listed.sort();
    assert_eq!(manifest_dirs(), listed);
}

/// manifestの下の`.em`は、どれも一番近いmanifestが並べたパッケージのもので、そのパッケージのテストのファイルか、
/// エントリか、ライブラリのモジュールである。エントリを置けない場所の`.em`は、どのテストも流さず検査もしない。
#[test]
fn no_other_program_lies_under_a_manifest() {
    let root = workspace();
    let listed: Vec<&str> = PACKAGES.iter().map(|p| p.dir).collect();
    let mut strays = Vec::new();
    walk(&root, &mut |path| {
        if !is_em(path) {
            return;
        }
        let nearest = path
            .ancestors()
            .skip(1)
            .take_while(|dir| dir.starts_with(&root))
            .find(|dir| dir.join(MANIFEST).is_file());
        if let Some(dir) = nearest {
            let dir = slashed(dir.strip_prefix(&root).unwrap());
            if !listed.contains(&dir.as_str()) {
                strays.push(slashed(path.strip_prefix(&root).unwrap()));
            }
        }
    });
    for package in PACKAGES {
        for (path, role) in programs(&package_dir(package)) {
            if role.is_none() {
                strays.push(slashed(path.strip_prefix(&root).unwrap()));
            }
        }
    }
    assert!(
        strays.is_empty(),
        "programs that are no test, entry or module of a listed package: {strays:?}"
    );
}

#[test]
fn the_ignore_mark_reads_its_reason() {
    assert_eq!(
        leading_marks("-- ignore:  slow under the 1 s rule \nmain () = ()\n", "--"),
        Ok(Marks {
            ignore: Some("slow under the 1 s rule".to_string()),
            ..Marks::default()
        })
    );
}

#[test]
fn a_malformed_ignore_mark_is_an_error() {
    for wrong in [
        "-- ignore:",
        "-- ignore:   ",
        "-- ignore",
        "-- ignore:slow",
        "-- ignore slow",
        "-- ignore (slow)",
        "-- ignore: a\n-- ignore: b",
    ] {
        assert!(leading_marks(wrong, "--").is_err(), "{wrong}");
    }
}

const MAIN: &str = "main : Unit -> <IO> Unit\nmain () = println \"hello\"\n";

#[test]
fn groups_split_the_ignored_files() {
    let dir = temp_project(
        "runner-groups",
        &[
            (MANIFEST, "[package]\nname = \"groups\"\n"),
            ("tests/a.em", MAIN),
            ("tests/b.em", &format!("-- ignore: slow\n{MAIN}")),
            ("tests/Sub/c.em", MAIN),
        ],
    );
    let tests = dir.join("tests");
    assert_eq!(disk_groups(&dir), [None, Some("Sub".to_string())]);
    assert_eq!(
        group_files(&dir, None, false),
        (vec![tests.join("a.em")], vec![tests.join("b.em")])
    );
    assert_eq!(
        group_files(&dir, Some("Sub"), false),
        (vec![tests.join("Sub").join("c.em")], vec![])
    );
}

#[test]
fn a_windows_skip_file_is_left_out_on_windows() {
    let dir = temp_project(
        "runner-windows",
        &[
            (MANIFEST, "[package]\nname = \"windows\"\n"),
            ("tests/a.em", &format!("-- windows: skip (x)\n{MAIN}")),
            (
                "tests/b.em",
                &format!("-- windows: skip (x)\n-- ignore: slow\n{MAIN}"),
            ),
            ("tests/c.em", MAIN),
        ],
    );
    let tests = dir.join("tests");
    assert_eq!(
        group_files(&dir, None, true),
        (vec![tests.join("c.em")], vec![])
    );
    assert_eq!(
        group_files(&dir, None, false),
        (
            vec![tests.join("a.em"), tests.join("c.em")],
            vec![tests.join("b.em")]
        )
    );
}

#[test]
fn a_file_is_a_test_an_entry_a_module_or_a_stray() {
    assert_eq!(role("tests/Sub/a.em", "src"), Some(Role::Test));
    assert_eq!(role("main.em", "src"), Some(Role::Entry));
    assert_eq!(role("examples/Demo/a.em", "src"), Some(Role::Entry));
    assert_eq!(role("src/Base/lower.em", "src"), Some(Role::Entry));
    assert_eq!(role("src/Base/Vec.em", "src"), Some(Role::Module));
    assert_eq!(role("lib/Base.em", "lib"), Some(Role::Module));
    assert_eq!(role("src/Base.em", "lib"), None);
    assert_eq!(role("misc/a.em", "src"), None);
}

/// テストの補助をパッケージの中の別のパッケージに置いても (`testing/`)、その`.em`は外のパッケージのエントリではない。
#[test]
fn entries_stop_at_a_nested_package() {
    let dir = temp_project(
        "runner-nested",
        &[
            (
                MANIFEST,
                "[package]\nname = \"outer\"\n\n[dev-dependencies]\ntesting = { path = \"testing\" }\n",
            ),
            ("main.em", MAIN),
            ("src/Base.em", "one : Int\none = 1\n"),
            ("tests/a.em", MAIN),
            ("testing/eml.toml", "[package]\nname = \"testing\"\n"),
            ("testing/src/Gen.em", "two : Int\ntwo = 2\n"),
            ("testing/tests/b.em", MAIN),
        ],
    );
    let relative = |path: &Path| slashed(path.strip_prefix(&dir).unwrap());
    let found: Vec<(String, Option<Role>)> = programs(&dir)
        .into_iter()
        .map(|(path, role)| (relative(&path), role))
        .collect();
    assert_eq!(
        found,
        [
            ("main.em".to_string(), Some(Role::Entry)),
            ("src/Base.em".to_string(), Some(Role::Module)),
            ("tests/a.em".to_string(), Some(Role::Test)),
        ]
    );
    check_entries_in(&dir);
}

#[test]
#[should_panic(expected = "1 of 1 files failed")]
fn a_file_without_the_summary_line_fails() {
    let dir = temp_project(
        "runner-summary",
        &[
            (MANIFEST, "[package]\nname = \"summary\"\n"),
            ("tests/a.em", MAIN),
        ],
    );
    run_files(&dir, &[], &[dir.join("tests").join("a.em")]);
}
