//! 継ぎ目を通したコンパイルが、同じプロセスの直接のコンパイルに等しいこと(docs/implementation/testing.mdの
//! 「継ぎ目のテスト」)。`front::equivalence::*`は、コーパスのどのファイルでも、`seam::exchange`に`seam::answer`を
//! フロントエンドとして渡した結果を、`Session`で直接コンパイルした結果と比べる。

use std::fs;
use std::path::{Path, PathBuf};

use eml_cli::Session;
use eml_cli::seam::{Captured, Key, Kind, answer, exchange, read_missing, split_header};
use eml_diagnostics::{has_errors, render};
use eml_hir::{ModuleSource, Request};

use crate::common::workspace;

/// `exchange`の結果と直接のコンパイルの結果が等しい。誤りの旗、診断のバイト、LIRの本文が直接のプログラムの
/// `write`に等しいこと、本文を読み戻したプログラムが直接のプログラムに等しいこと、読んだ鍵が直接の読み込みの問うた
/// 鍵に等しいことを求める。各回の足りない鍵の応答は、直接の読み込みがその鍵を問うた順に鍵を並べる。`what`は失敗の
/// 文に書く。
fn agree(what: &str, kind: Kind, request: &Request<'_>, source: &dyn ModuleSource) {
    let mut rounds: Vec<Vec<Key>> = Vec::new();
    let seam = exchange(kind, request, source, |bytes| {
        let reply = answer(bytes);
        if let Captured::Bytes(stdout) = &reply.stdout
            && let Ok(body) = split_header(stdout)
            && body.starts_with(b"missing")
        {
            rounds.push(read_missing(body).unwrap());
        }
        Ok(reply)
    })
    .unwrap_or_else(|error| panic!("{what}: {error}"));
    let direct = Session::load(request, source);
    let (diagnostics, program) = match kind {
        Kind::Lir => {
            let compiled = direct.compile_with(eml_core_ir::lower);
            (compiled.diagnostics, compiled.program)
        }
        Kind::Check | Kind::Library => (direct.check().diagnostics, None),
    };
    assert_eq!(
        seam.errors,
        has_errors(&diagnostics),
        "{what}: the error flag"
    );
    let rendered = render(&diagnostics, direct.files());
    assert!(
        seam.diagnostics == rendered,
        "{what}: the diagnostics differ\n--- seam ---\n{}--- direct ---\n{rendered}",
        seam.diagnostics
    );
    match (program, seam.lir) {
        (Some(program), Some(body)) => {
            assert!(
                body == eml_lir::text::write(&program),
                "{what}: the body is not the text of the direct program"
            );
            assert!(
                eml_lir::text::read(&body) == Ok(program),
                "{what}: the body does not read back to the direct program"
            );
        }
        (None, None) => {}
        (program, lir) => panic!(
            "{what}: the direct program is {}, the seam LIR is {}",
            if program.is_some() { "some" } else { "none" },
            if lir.is_some() { "some" } else { "none" }
        ),
    }
    let looked_up: Vec<Key> = direct
        .lookups()
        .map(|(package, path, _)| Key {
            package,
            path: path.clone(),
        })
        .collect();
    for (round, keys) in rounds.iter().enumerate() {
        let in_order: Vec<&Key> = looked_up.iter().filter(|key| keys.contains(key)).collect();
        assert!(
            keys.iter().eq(in_order.iter().copied()),
            "{what}: round {round} asks {keys:?}, the direct load asked them in the order {in_order:?}"
        );
    }
    let mut asked = looked_up;
    asked.sort();
    assert_eq!(seam.read, asked, "{what}: the keys read");
}

/// エントリのファイル`path`を、`eml run`と`eml check`と同じ探し方で読んで比べる。
fn agree_on_entry(kind: Kind, path: &Path) {
    let what = path
        .strip_prefix(workspace())
        .unwrap_or(path)
        .display()
        .to_string();
    let entry =
        eml_cli::package::for_entry(path, None).unwrap_or_else(|error| panic!("{what}: {error}"));
    let text = fs::read_to_string(path).unwrap();
    agree(&what, kind, &entry.request(&text), &entry.source());
}

/// `dir`の直下の`.em`のファイル。名前の順に並ぶ。
fn em_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "em"))
        .collect();
    files.sort();
    files
}

/// `tests/ui`、`bench/`、`bench/compiler`のコーパス。どれもファイルを集めて流すテストで、`.config/nextest.toml`に
/// 登録する(docs/implementation/testing.mdの「性能のテスト」)。
mod equivalence {
    use std::borrow::Cow;
    use std::path::Path;

    use eml_cli::seam::Kind;
    use eml_hir::{ModulePath, Request, Target};

    use super::{agree, agree_on_entry, em_files};
    use crate::common::{for_each_file, for_each_file_under, run_all, workspace};
    use crate::ui::{Entry, classify, ui_root};

    /// `run/`の分類ごとのテスト`front::equivalence::run::<分類>`を作る。並びは`ui::run_categories!`と同じで、
    /// `front::the_categories_are_those_of_ui`が比べる。
    macro_rules! categories {
        ($($category:ident)*) => {
            pub(crate) const RUN_CATEGORIES: &[&str] = &[$(stringify!($category)),*];

            mod run {
                $(#[test]
                fn $category() {
                    super::run_category(stringify!($category));
                })*
            }
        };
    }

    categories! {
        arrays r#async basics bits borrow byte bytes chars classes data effects ffi files float functions gui heap http io
        kinds linearity lists modules panic par patterns records reuse runtime scripts std strings tls unboxed unwind var
    }

    /// `top`の下の各テストのエントリを比べる。
    fn entries_under(top: &str, dir: &Path, kind: Kind) {
        // `run/`と`run-fail/`のエントリは実行の印を持てるので、印を読むときに許す
        for_each_file_under(&ui_root().join(top), dir, "em", true, |path, _| {
            if let Entry::Test(_) = classify(path, top) {
                agree_on_entry(kind, path);
            }
        });
    }

    fn run_category(test: &str) {
        let dir = ui_root()
            .join("run")
            .join(test.strip_prefix("r#").unwrap_or(test));
        entries_under("run", &dir, Kind::Lir);
    }

    #[test]
    fn run_fail() {
        entries_under("run-fail", &ui_root().join("run-fail"), Kind::Lir);
    }

    #[test]
    fn check_fail() {
        let top = ui_root().join("check-fail");
        for_each_file(&top, "em", false, |path, _| {
            if let Entry::Test(_) = classify(path, "check-fail") {
                agree_on_entry(Kind::Check, path);
            }
        });
    }

    #[test]
    fn bench() {
        run_all(&em_files(&workspace().join("bench")), |path| {
            agree_on_entry(Kind::Lir, path)
        });
    }

    /// `bench/compiler`の入りのファイルとテストは`lir`の要求で、`eml.toml`はライブラリの検査(`library`の要求)で比べる。
    #[test]
    fn bench_compiler() {
        let package = workspace().join("bench/compiler");
        let mut files = em_files(&package);
        files.extend(em_files(&package.join("tests")));
        assert_eq!(files.len(), 9, "{files:?}");
        run_all(&files, |path| agree_on_entry(Kind::Lir, path));

        let project = eml_cli::package::for_manifest(&package.join("eml.toml")).unwrap();
        let modules = project.library_modules().unwrap();
        let modules: Vec<(ModulePath, &str)> = modules
            .iter()
            .map(|(path, text)| (path.clone(), text.as_str()))
            .collect();
        let request = Request {
            packages: Cow::Borrowed(project.packages()),
            target: Target::Library(&modules),
        };
        agree(
            "bench/compiler/eml.toml",
            Kind::Library,
            &request,
            &project.source(),
        );
    }
}

/// 一致のテストの分類は、UIのテストの分類と同じ並びである。分類を足して片方に書き忘れると、その分類のファイルを比べる
/// テストがなくなるためである。
#[test]
fn the_categories_are_those_of_ui() {
    assert_eq!(equivalence::RUN_CATEGORIES, crate::ui::RUN_CATEGORIES);
}
