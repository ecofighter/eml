//! 継ぎ目を通したコンパイルが、同じプロセスの直接のコンパイルに等しいこと(docs/implementation/testing.mdの
//! 「継ぎ目のテスト」)。`front::equivalence::*`は、コーパスのどのファイルでも、`seam::exchange`に`seam::answer`を
//! フロントエンドとして渡した結果を、`Session`で直接コンパイルした結果と比べる。`front::process::*`と
//! `front::totality::*`は、本物のプロセスの`--front`を確かめる。

use std::fs;
use std::path::{Path, PathBuf};

use eml_cli::Session;
use eml_cli::package::Key;
use eml_cli::seam::{Captured, Kind, answer, exchange, read_missing, split_header};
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

/// `eml`のプロセスを`dir`で走らせて出力を集める。`env`は足す環境変数である。
pub(crate) fn eml_in(dir: &Path, args: &[&str], env: &[(&str, &Path)]) -> std::process::Output {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_eml"));
    command.args(args).current_dir(dir);
    for (key, value) in env {
        command.env(key, value);
    }
    crate::common::collect_within(&mut command, std::time::Duration::from_secs(20))
}

/// 本物のプロセスで、`eml --front eml`が`--front`なしの`eml`と同じ標準出力、標準エラー、終了コードを返すこと
/// (docs/implementation/testing.mdの「継ぎ目のテスト」)。どのテストも直接の`eml`を1つと、バックエンドの`eml`を1つ起こし、バックエンドは
/// フロントエンドの`eml lir`を回の数だけ起こす。
pub(crate) mod process {
    use std::path::Path;
    use std::process::Output;

    use super::eml_in;
    use crate::common::temp_project;
    use crate::ui::ui_root;

    /// `command`を、`--front`なしとありで`dir`で走らせる。`--front`はコマンドの直後に置く。
    pub(crate) fn both(dir: &Path, command: &str, args: &[&str]) -> (Output, Output) {
        let direct: Vec<&str> = [command].into_iter().chain(args.iter().copied()).collect();
        let fronted: Vec<&str> = [command, "--front", env!("CARGO_BIN_EXE_eml")]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        (eml_in(dir, &direct, &[]), eml_in(dir, &fronted, &[]))
    }

    pub(crate) fn agree(what: &str, (direct, fronted): (Output, Output)) -> Output {
        assert_eq!(
            String::from_utf8_lossy(&fronted.stderr),
            String::from_utf8_lossy(&direct.stderr),
            "{what}: the standard error"
        );
        assert_eq!(fronted.stdout, direct.stdout, "{what}: the standard output");
        assert_eq!(
            fronted.status.code(),
            direct.status.code(),
            "{what}: the code"
        );
        direct
    }

    /// importを1つ持つプログラムは、足りない鍵の回を1つ挟んで2回でコンパイルが終わる。
    const TWO_ROUNDS: &str = "run/modules/import_list/main.em";

    #[test]
    fn check_two_rounds() {
        let output = agree("check", both(&ui_root(), "check", &[TWO_ROUNDS]));
        assert_eq!(output.status.code(), Some(0));
    }

    #[test]
    fn run_two_rounds() {
        let output = agree("run", both(&ui_root(), "run", &[TWO_ROUNDS]));
        assert_eq!(output.status.code(), Some(0));
        assert!(!output.stdout.is_empty());
    }

    /// 誤りのあるモジュールをimportするプログラム。診断のバイトと終了コード1が等しい。
    #[test]
    fn run_with_errors() {
        let dir = temp_project(
            "front-run-errors",
            &[
                (
                    "main.em",
                    "import Lib\n\nmain : Unit -> <IO> Unit\nmain () = println Lib.x\n",
                ),
                ("Lib.em", "pub x : String\nx = 1\n"),
            ],
        );
        let output = agree("run", both(&dir, "run", &["main.em"]));
        assert_eq!(output.status.code(), Some(1));
        assert!(!output.stderr.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// LIRの上限を超えるプログラムは、`--front`の有無によらず、同じ1行を書いて終了コード1で終わり、`build`は出力を
    /// 作らない(docs/implementation/status.mdの「上限」)。タプルの欄は`MAX_LIST`を1つ超える。
    #[test]
    fn over_a_limit() {
        let source = format!(
            "import std.List\n\nf : Int -> <Panic> Int\nf x = if x < 0 then f (x + 1) else x\n\n\
             main : Unit -> <IO, Panic> Unit\nmain () =\n  let x = f 0\n  println (show (List.length [({})]))\n",
            vec!["x"; eml_lir::MAX_LIST + 1].join(", ")
        );
        let dir = temp_project("front-over-a-limit", &[("main.em", &source)]);
        for (command, args) in [
            ("run", &["main.em"][..]),
            ("build", &["-o", "out", "main.em"][..]),
        ] {
            let output = agree(command, both(&dir, command, args));
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.starts_with("error: the program exceeds a limit of the LIR: ")
                    && stderr.contains("but a constructor has at most 32768")
                    && stderr.lines().count() == 1,
                "{command}: {stderr}"
            );
            assert_eq!(output.status.code(), Some(1), "{command}");
        }
        assert!(!dir.join("out").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `--link`のKEYはLIRのCの表で確かめるので、どちらの道でも同じリンクの誤りで2で終わる。
    #[test]
    fn unknown_link_key() {
        let output = agree(
            "run",
            both(
                &ui_root(),
                "run",
                &["--link", "nope=x", "run/basics/hello.em"],
            ),
        );
        assert_eq!(output.status.code(), Some(2));
    }

    /// 偽の実行系と、objectを`-o`へ写すリンカで組むと、objectのバイトと出力が等しい。
    #[cfg(unix)]
    #[test]
    fn build_object() {
        use crate::cli::build::{fake_linker, fake_runtime};

        let dir = temp_project(
            "front-build-object",
            &[(
                "main.em",
                "main : Unit -> <IO> Unit\nmain () = println \"hi\"\n",
            )],
        );
        let runtime = fake_runtime(&dir, |text| text);
        let linker = fake_linker(&dir, "linker", COPIES_THE_OBJECT);
        let linker = linker.to_str().unwrap();
        let env = [("EML_RUNTIME_DIR", runtime.as_path())];
        let direct = eml_in(
            &dir,
            &["build", "--linker", linker, "-o", "direct", "main.em"],
            &env,
        );
        let fronted = eml_in(
            &dir,
            &[
                "build",
                "--front",
                env!("CARGO_BIN_EXE_eml"),
                "--linker",
                linker,
                "-o",
                "fronted",
                "main.em",
            ],
            &env,
        );
        agree("build", (direct, fronted));
        let direct = std::fs::read(dir.join("direct")).unwrap();
        assert!(!direct.is_empty());
        assert!(
            direct == std::fs::read(dir.join("fronted")).unwrap(),
            "the objects differ"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `.o`か`.obj`の引数を`-o`の次の引数のファイルへ写すリンカ。
    #[cfg(unix)]
    pub(crate) const COPIES_THE_OBJECT: &str = "while [ $# -gt 0 ]; do\n  case \"$1\" in\n    -o) out=$2; shift ;;\n    *.o|*.obj) object=$1 ;;\n  esac\n  shift\ndone\ncp \"$object\" \"$out\"";
}

/// どんなフロントエンドの振る舞いにも、バックエンドは決めた1行を書いて2で終わり、フロントエンドが割り込まれたら何も書かずに130か143で
/// 終わる(docs/spec/seam.mdの「誤りと終了コード」)。フロントエンドは、決めた標準出力と標準エラーを書いて決めた
/// コードで終わる`#!/bin/sh`のスクリプトである。
#[cfg(unix)]
pub(crate) mod totality {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Output;

    use eml_cli::seam::DIGEST;

    use super::eml_in;
    use crate::cli::build::{fake_linker, fake_runtime};
    use crate::common::temp_project;

    const HELLO: &str = "main : Unit -> <IO> Unit\nmain () = println \"hi\"\n";

    /// `name`のディレクトリに`main.em`と、`body`を本体とするフロントエンド`front`を置く。
    fn project(name: &str, body: &str) -> (PathBuf, PathBuf) {
        let dir = temp_project(name, &[("main.em", HELLO)]);
        let front = fake_linker(&dir, "front", body);
        (dir, front)
    }

    /// `body`のフロントエンドで`eml COMMAND --front front main.em`を走らせる。
    fn with_front(name: &str, command: &str, body: &str) -> (Output, PathBuf, PathBuf) {
        let (dir, front) = project(name, body);
        let output = eml_in(
            &dir,
            &[command, "--front", front.to_str().unwrap(), "main.em"],
            &[],
        );
        (output, dir, front)
    }

    /// バックエンドが`error: front end `{front}`: {text}`の1行だけを書き、2で終わる。`before`はその前に写すフロントエンドの標準エラーである。
    fn refused(name: &str, command: &str, body: &str, before: &str, text: &str) {
        let (output, dir, front) = with_front(name, command, body);
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!("{before}error: front end `{}`: {text}\n", front.display()),
            "{name}"
        );
        assert!(output.stdout.is_empty(), "{name}");
        assert_eq!(output.status.code(), Some(2), "{name}");
        let _ = fs::remove_dir_all(dir);
    }

    /// 見出しの後に`body`を書く`printf`の行。
    fn header_and(body: &str) -> String {
        format!("printf 'eml-lir {DIGEST}\\n{body}'")
    }

    #[test]
    fn exit_code_3() {
        refused(
            "front-code-3",
            "check",
            "echo boom >&2\nexit 3",
            "boom\n",
            "failed (exit code 3)",
        );
    }

    #[test]
    fn killed() {
        refused(
            "front-killed",
            "check",
            "kill -KILL $$",
            "",
            "failed (killed)",
        );
    }

    /// フロントエンドが割り込まれたら、バックエンドは何も書かずに、SIGINTなら130、SIGTERMなら143で終わる。
    #[test]
    fn interrupted() {
        for (signal, code) in [("INT", 130), ("TERM", 143)] {
            let (output, dir, _) =
                with_front("front-interrupted", "run", &format!("kill -{signal} $$"));
            assert!(output.stdout.is_empty(), "{signal}");
            assert!(
                output.stderr.is_empty(),
                "{signal}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(output.status.code(), Some(code), "{signal}");
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn cannot_run() {
        let dir = temp_project("front-cannot-run", &[("main.em", HELLO)]);
        let missing = dir.join("no-such-front");
        let output = eml_in(
            &dir,
            &["check", "--front", missing.to_str().unwrap(), "main.em"],
            &[],
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = format!("error: front end `{}`: cannot run it: ", missing.display());
        assert!(
            stderr.starts_with(&line) && stderr.lines().count() == 1,
            "{stderr}"
        );
        assert_eq!(output.status.code(), Some(2));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn digest() {
        let other = if DIGEST == "0123456789abcdef" {
            "fedcba9876543210"
        } else {
            "0123456789abcdef"
        };
        refused(
            "front-digest",
            "check",
            &format!("printf 'eml-lir {other}\\n'"),
            "",
            &format!("its seam digest is {other}; this eml has {DIGEST}"),
        );
    }

    #[test]
    fn malformed() {
        refused(
            "front-malformed",
            "check",
            "printf 'nonsense\\n'",
            "",
            "malformed response: byte 0: expected an `eml-lir <digest>` line",
        );
    }

    #[test]
    fn unknown_package() {
        refused(
            "front-unknown-package",
            "check",
            &header_and("missing\\nkey 9 \"A\"\\n"),
            "",
            "asked for package 9, which is not in the graph",
        );
    }

    /// どの回も同じ鍵を問うフロントエンド。2回目の回で、答えた鍵を繰り返したとして断る。
    #[test]
    fn repeated_key() {
        refused(
            "front-repeated-key",
            "check",
            &header_and("missing\\nkey 0 \"A\"\\n"),
            "",
            "asked for \"A\" of package 0 twice",
        );
    }

    #[test]
    fn missing_with_diagnostics() {
        refused(
            "front-missing-diagnostics",
            "check",
            &format!(
                "{}\necho warning >&2",
                header_and("missing\\nkey 0 \"A\"\\n")
            ),
            "",
            "a missing-keys response has diagnostics",
        );
    }

    #[test]
    fn lir_for_check() {
        refused(
            "front-lir-for-check",
            "check",
            &header_and("entry f\\n"),
            "",
            "a check request got LIR",
        );
    }

    #[test]
    fn no_lir() {
        refused(
            "front-no-lir",
            "run",
            &header_and(""),
            "",
            "an answer without errors to a lir request has no LIR",
        );
    }

    #[test]
    fn diagnostics_not_utf8() {
        refused(
            "front-not-utf8",
            "check",
            &format!("{}\nprintf '\\377' >&2\nexit 1", header_and("")),
            "",
            "the diagnostics are not UTF-8",
        );
    }

    #[test]
    fn lir_does_not_read() {
        let error = eml_lir::text::read("entry f\n").unwrap_err();
        refused(
            "front-unreadable",
            "run",
            &header_and("entry f\\n"),
            "",
            &format!("its LIR does not read: {error}"),
        );
    }

    /// 読めても、`println`に渡した文字列をもう一度使うLIRは、verifierが断る。
    #[test]
    fn the_verifier_rejects() {
        let lir = concat!(
            "effect std.Prelude.IO { never io_failed(enum, obj) -> never }\n",
            "entry entry$main\n",
            "fn entry$main() -> unit {\n",
            "  scope s0: generated \"entry$main\"\n",
            "  scope s1: function \"main\" @\"main.em\":2:6..2:23 <- @s0\n",
            "  let s.0: obj = const \"hi\" @\"main.em\":2:19 s1\n",
            "  let t.1: unit = extern std.Prelude.println(s.0) @\"main.em\":2:11 s1\n",
            "  let t.2: unit = extern std.Prelude.println(s.0) @\"main.em\":2:11 s1\n",
            "  return t.2 @\"main.em\":2:11 s1\n",
            "}\n",
        );
        let program = eml_lir::text::read(lir).unwrap_or_else(|error| panic!("{error}"));
        assert!(eml_lir::verify(&program).is_err());
        let dir = temp_project("front-rejected", &[("main.em", HELLO), ("body.lir", lir)]);
        let body = format!(
            "printf 'eml-lir {DIGEST}\\n'\ncat \"{}\"",
            dir.join("body.lir").display()
        );
        let front = fake_linker(&dir, "front", &body);
        let output = eml_in(
            &dir,
            &["run", "--front", front.to_str().unwrap(), "main.em"],
            &[],
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = format!(
            "error: front end `{}`: the verifier rejects its LIR: ",
            front.display()
        );
        assert!(
            stderr.starts_with(&line) && stderr.lines().count() == 1,
            "{stderr}"
        );
        assert_eq!(output.status.code(), Some(2));
        let _ = fs::remove_dir_all(dir);
    }

    /// 構造体のReprを20,000段入れ子にしたLIRも、`run`と`build`は読めないLIRの1行で断る。読み手は深さの上限を超える
    /// 前に断るので、スタックを使い切らない(docs/spec/lir.mdの「読み戻し」)。
    #[test]
    fn a_deep_struct_repr() {
        let depth = 20_000;
        let lir = format!(
            "layout A {{ A(tobj) }}\nentry f\nfn f(x.0: {}int{}) -> int {{\n  return 0\n}}\n",
            "A{".repeat(depth),
            "}".repeat(depth)
        );
        let error = eml_lir::text::read(&lir).unwrap_err();
        for command in ["run", "build"] {
            let dir = temp_project(
                &format!("front-deep-{command}"),
                &[("main.em", HELLO), ("body.lir", &lir)],
            );
            let body = format!(
                "printf 'eml-lir {DIGEST}\\n'\ncat \"{}\"",
                dir.join("body.lir").display()
            );
            let front = fake_linker(&dir, "front", &body);
            let runtime = fake_runtime(&dir, |text| text);
            let output = eml_in(
                &dir,
                &[command, "--front", front.to_str().unwrap(), "main.em"],
                &[("EML_RUNTIME_DIR", runtime.as_path())],
            );
            assert_eq!(
                String::from_utf8_lossy(&output.stderr),
                format!(
                    "error: front end `{}`: its LIR does not read: {error}\n",
                    front.display()
                ),
                "{command}"
            );
            assert!(output.stdout.is_empty(), "{command}");
            assert_eq!(output.status.code(), Some(2), "{command}");
            assert!(!dir.join("main").exists(), "{command}");
            let _ = fs::remove_dir_all(dir);
        }
    }

    /// 2つの組み込みのエフェクトと、`()`を返す入口を持つLIR。`before`は入口の前に、`after`は入口の後に置く。
    fn program(before: &str, after: &str) -> String {
        format!(
            "{before}effect core.Prelude.Panic {{ never panicked(obj) -> never }}\n\
             effect std.Prelude.IO {{ never io_failed(enum, obj) -> never }}\n\
             entry entry$main\nfn entry$main() -> unit {{\n  return ()\n}}\n{after}"
        )
    }

    /// `lir`を返すフロントエンドで`eml COMMAND --front front main.em`を走らせる。`build`には偽の実行系を渡す。
    fn reply(name: &str, command: &str, lir: &str) -> (Output, PathBuf, PathBuf) {
        let dir = temp_project(name, &[("main.em", HELLO), ("body.lir", lir)]);
        let body = format!(
            "printf 'eml-lir {DIGEST}\\n'\ncat \"{}\"",
            dir.join("body.lir").display()
        );
        let front = fake_linker(&dir, "front", &body);
        let runtime = fake_runtime(&dir, |text| text);
        let args: &[&str] = match command {
            "run" => &["run", "--load-only"],
            _ => &[command],
        };
        let front_path = front.to_str().unwrap().to_string();
        let mut all: Vec<&str> = args.to_vec();
        all.extend(["--front", &front_path, "main.em"]);
        let output = eml_in(&dir, &all, &[("EML_RUNTIME_DIR", runtime.as_path())]);
        (output, dir, front)
    }

    /// 継ぎ目から読む、合うcaseも`default`もない`switch`を持つLIR。`f`に`7`を渡す。
    pub(crate) const NO_CASE: &str = "\
effect core.Prelude.Panic { never panicked(obj) -> never }
effect std.Prelude.IO { never io_failed(enum, obj) -> never }
entry entry$main
fn entry$main() -> unit {
  let r.0: int = call f(7)
  return ()
}
fn f(n.0: int) -> int {
  switch n.0 { 0 | 1 -> b1, 3 -> b2 }
b1:
  return 1
b2:
  return 2
}
";

    /// 合うcaseのない値は、速いモードでも検査モードでも内部の誤りで止まる(docs/spec/lir.mdの「エンジンの約束」の
    /// R-19)。
    #[test]
    fn a_switch_without_a_case_stops_the_run() {
        for debug in [false, true] {
            let dir = temp_project(
                &format!("front-no-case-{debug}"),
                &[("main.em", HELLO), ("body.lir", NO_CASE)],
            );
            let body = format!(
                "printf 'eml-lir {DIGEST}\\n'\ncat \"{}\"",
                dir.join("body.lir").display()
            );
            let front = fake_linker(&dir, "front", &body);
            let front = front.to_str().unwrap();
            let mut args = vec!["run", "--front", front];
            if debug {
                args.push("--debug");
            }
            args.push("main.em");
            let output = eml_in(&dir, &args, &[]);
            assert_eq!(
                String::from_utf8_lossy(&output.stderr),
                "runtime error: internal error: a switch has no case for its value in `<native code>`\n",
                "--debug {debug}"
            );
            assert!(output.stdout.is_empty());
            assert_eq!(output.status.code(), Some(1), "--debug {debug}");
            let _ = fs::remove_dir_all(dir);
        }
    }

    /// 宣言する並びが上限を超えるLIRは、`run`も`build`もLIRの上限の1行で断り、下ろしの中でpanicしない
    /// (docs/spec/lir.mdの「verifier」)。
    #[test]
    fn lists_over_the_bound() {
        let n = 70_000;
        let ints = |prefix: &str, n: usize| -> String {
            (0..n)
                .map(|i| format!("{prefix}.{i}: int"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let many = |item: &str, n: usize| vec![item; n].join(", ");
        let results = format!(
            "fn g() -> ({}) {{\n  return ({})\n}}\n",
            many("int", n),
            many("0", n)
        );
        let cases = [
            (
                "params",
                program(
                    "",
                    &format!("fn g({}) -> int {{\n  return 0\n}}\n", ints("x", 100_000)),
                ),
                "`g` has 100000 parameters, but a function has at most 8000 in `g`",
            ),
            (
                "block",
                program(
                    "",
                    &format!(
                        "fn g() -> int {{\n  jump b1({})\nb1({}):\n  return 0\n}}\n",
                        many("0", n),
                        ints("x", n)
                    ),
                ),
                "b1 has 70000 parameters, but a block has at most 32768 in `g`",
            ),
            (
                "results",
                program(
                    "",
                    &format!(
                        "fn h() -> int {{\n  let ({}) = call g()\n  return r.0\n}}\n{results}",
                        ints("r", n)
                    ),
                ),
                "`g` has 70000 results, but a function has at most 6 in `g`",
            ),
            (
                "unbox",
                program(
                    &format!("layout W {{ W({}) }}\n", many("int", n)),
                    &format!(
                        "fn h(w.0: obj) -> int {{\n  let ({}) = unbox w.0 W\n  return 0\n}}\n",
                        (1..=n)
                            .map(|i| format!("a.{i}: int"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ),
                "`W` #0 has 70000 fields, but a constructor has at most 32768 in `W`",
            ),
        ];
        for (name, lir, message) in cases {
            for command in ["run", "build"] {
                let (output, dir, _) =
                    reply(&format!("front-list-{name}-{command}"), command, &lir);
                assert_eq!(
                    String::from_utf8_lossy(&output.stderr),
                    format!("error: the program exceeds a limit of the LIR: {message}\n"),
                    "{name} {command}"
                );
                assert!(output.stdout.is_empty(), "{name} {command}");
                assert_eq!(output.status.code(), Some(1), "{name} {command}");
                let _ = fs::remove_dir_all(dir);
            }
        }
    }

    /// セッションのエフェクトが65535個を超えるLIRは、下ろしの前の確かめが誤りで断り、panicしない
    /// (docs/spec/object-model.mdの「evidenceの3つの物体」)。
    #[test]
    fn too_many_effects() {
        let effects: String = (0..65_534)
            .map(|i| format!("effect E{i} {{ op() -> unit }}\n"))
            .collect();
        let lir = program(&effects, "");
        for (command, text, code) in [
            (
                "run",
                "runtime error: internal error: the program takes the session past 65535 effects in `entry$main`\n",
                1,
            ),
            (
                "build",
                "error: cannot build the object: cannot lower the program: the program takes the session past 65535 effects\n",
                2,
            ),
        ] {
            let (output, dir, _) = reply(&format!("front-effects-{command}"), command, &lir);
            assert_eq!(String::from_utf8_lossy(&output.stderr), text, "{command}");
            assert_eq!(output.status.code(), Some(code), "{command}");
            let _ = fs::remove_dir_all(dir);
        }
    }

    /// 引数が`MAX_LIST`個のブロックは、検査を通り、panicせずに下ろせる。下ろしが足す引数を入れても、Craneliftの
    /// 上限に届かない(docs/spec/lir.mdの「verifier」)。
    #[test]
    fn a_block_at_the_bound_lowers() {
        let n = eml_lir::MAX_LIST;
        let lir = program(
            "",
            &format!(
                "fn g() -> int {{\n  jump b1({})\nb1({}):\n  return 0\n}}\n",
                vec!["0"; n].join(", "),
                (0..n)
                    .map(|i| format!("x.{i}: int"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
        let (output, dir, _) = reply("front-list-at-bound", "run", &lir);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "");
        assert_eq!(output.status.code(), Some(0));
        let _ = fs::remove_dir_all(dir);
    }

    /// 引数が`MAX_PARAMS`個の関数は、検査を通り、下ろしが引数を足しても呼び出しの規約に収まる。末尾呼び出しは、x64で
    /// 引数の置き場が足りないと下ろせないので、呼ぶ側も置く(docs/spec/lir.mdの「verifier」)。
    #[test]
    fn a_function_at_the_parameter_bound_lowers() {
        let n = eml_lir::MAX_PARAMS;
        let params: Vec<String> = (0..n).map(|i| format!("x.{i}: int")).collect();
        let lir = program(
            "",
            &format!(
                "fn g({}) -> int {{\n  return x.0\n}}\nfn h() -> int {{\n  tail call g({})\n}}\n",
                params.join(", "),
                vec!["0"; n].join(", ")
            ),
        );
        let (output, dir, _) = reply("front-params-at-bound", "run", &lir);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "");
        assert_eq!(output.status.code(), Some(0));
        let _ = fs::remove_dir_all(dir);
    }

    /// 引数が`MAX_PARAMS`より多い`apply`は、末尾でない所でも末尾の所でも、x64の`tail`の引数の上限を超える署名を
    /// 作らずに下ろせ、正しく走る(docs/spec/native.mdの「関数の値」)。aarch64の`tail`はこの数の引数を置けるので、
    /// 前の下ろしで落ちるのはx64だけである。
    #[test]
    fn an_apply_wider_than_the_parameter_bound_runs() {
        let n = 8_195;
        assert!(n > eml_lir::MAX_PARAMS);
        let args = |last: &str| {
            let mut args = vec!["&id"; n - 1];
            args.push(last);
            args.join(", ")
        };
        let around = |body: &str, after: &str| {
            format!(
                "effect core.Prelude.Panic {{ never panicked(obj) -> never }}\n\
                 effect std.Prelude.IO {{ never io_failed(enum, obj) -> never }}\n\
                 entry entry$main\n\
                 fn entry$main() -> unit {{\n  let b.0: tobj = box 5\n{body}  \
                 let t.2: int = unbox t.1\n  decref t.1\n  let t.3: obj = extern \"core.Prelude.Show Int.show\"(t.2)\n  \
                 let t.4: unit = extern std.Prelude.println(t.3)\n  return t.4\n}}\n\
                 fn id(x.0: tobj) -> tobj {{\n  return x.0\n}}\n{after}"
            )
        };
        let cases = [
            (
                "front-apply-over-params",
                around(
                    &format!("  let t.1: tobj = apply &id({})\n", args("b.0")),
                    "",
                ),
            ),
            (
                "front-tail-apply-over-params",
                around(
                    "  let t.1: tobj = call wrap(b.0)\n",
                    &format!(
                        "fn wrap(x.0: tobj) -> tobj {{\n  tail apply &id({})\n}}\n",
                        args("x.0")
                    ),
                ),
            ),
        ];
        for (name, lir) in cases {
            let output = run_front(name, &lir);
            assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{name}");
            assert_eq!(String::from_utf8_lossy(&output.stdout), "5\n", "{name}");
            assert_eq!(output.status.code(), Some(0), "{name}");
        }
    }

    /// `never`の節の`int`の束縛は、`box`を通して`apply`の引数になる。制御が届かないコードも下ろすので、verifierを通った
    /// プログラムの下ろしはpanicしない(docs/spec/seam.mdの「`--front`」、docs/spec/lir.mdの「verifier」)。
    #[test]
    fn a_never_bound_value_as_an_apply_argument_lowers() {
        let lir = "effect core.Prelude.Panic { never panicked(obj) -> never }\n\
             effect std.Prelude.IO { never io_failed(enum, obj) -> never }\n\
             entry entry$main\n\
             fn entry$main() -> unit {\n  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)\n  \
             let x.1: int = clause core.Prelude.Panic.panicked(s.0)\n  let b.2: tobj = box x.1\n  let t.3: tobj = apply &id(b.2)\n  \
             decref t.3\n  return ()\n}\n\
             fn id(x.0: tobj) -> tobj {\n  return x.0\n}\n";
        let (output, dir, _) = reply("front-never-apply-operand", "run", lir);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "");
        assert_eq!(output.status.code(), Some(0));
        let _ = fs::remove_dir_all(dir);
    }

    /// `lir`を返すフロントエンドで、`eml run --front front main.em`をコードを走らせるところまで流す。
    fn run_front(name: &str, lir: &str) -> Output {
        let dir = temp_project(name, &[("main.em", HELLO), ("body.lir", lir)]);
        let body = format!(
            "printf 'eml-lir {DIGEST}\\n'\ncat \"{}\"",
            dir.join("body.lir").display()
        );
        let front = fake_linker(&dir, "front", &body);
        let output = eml_in(
            &dir,
            &["run", "--front", front.to_str().unwrap(), "main.em"],
            &[],
        );
        let _ = fs::remove_dir_all(dir);
        output
    }

    /// 結果が`MAX_RESULTS`個の関数は、戻り値がレジスタに収まり、下ろせる(docs/spec/lir.mdの「verifier」)。
    #[test]
    fn a_function_at_the_result_bound_lowers() {
        let n = eml_lir::MAX_RESULTS;
        let many = |item: &str| vec![item; n].join(", ");
        let taken: Vec<String> = (0..n).map(|i| format!("r.{i}: int")).collect();
        let lir = program(
            "",
            &format!(
                "fn g() -> ({}) {{\n  return ({})\n}}\nfn h() -> int {{\n  let ({}) = call g()\n  return r.0\n}}\n",
                many("int"),
                many("0"),
                taken.join(", ")
            ),
        );
        let (output, dir, _) = reply("front-results-at-bound", "run", &lir);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "");
        assert_eq!(output.status.code(), Some(0));
        let _ = fs::remove_dir_all(dir);
    }

    /// 標準入力を読む前に標準出力へ1 MiBを書くフロントエンドとも、バックエンドは行き詰まらない。バックエンドはパイプを持たないためである。
    #[test]
    fn a_mebibyte_before_reading_the_request() {
        refused(
            "front-mebibyte",
            "check",
            "head -c 1048576 /dev/zero\ncat >/dev/null",
            "",
            "malformed response: byte 0: expected an `eml-lir <digest>` line",
        );
    }

    /// 上限を1バイト超える標準出力は、読まずに断る。`truncate`は疎なファイルを作るので、ディスクを使わない
    /// (docs/implementation/testing.mdの「継ぎ目のテスト」)。
    #[cfg(target_os = "linux")]
    #[test]
    fn output_over_the_cap() {
        refused(
            "front-over-the-cap",
            "check",
            "truncate -s 1073741825 /dev/stdout",
            "",
            "an output exceeds 1073741824 bytes",
        );
    }

    /// `build`の下で要約値が違えば、バックエンドは何も作らずに2で終わり、`-o`のファイルを残さない。
    #[test]
    fn a_wrong_digest_leaves_no_output() {
        let other = if DIGEST == "0123456789abcdef" {
            "fedcba9876543210"
        } else {
            "0123456789abcdef"
        };
        let (dir, front) = project(
            "front-build-digest",
            &format!("printf 'eml-lir {other}\\n'"),
        );
        let runtime = fake_runtime(&dir, |text| text);
        let output = eml_in(
            &dir,
            &[
                "build",
                "--front",
                front.to_str().unwrap(),
                "-o",
                "app",
                "main.em",
            ],
            &[("EML_RUNTIME_DIR", runtime.as_path())],
        );
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!(
                "error: front end `{}`: its seam digest is {other}; this eml has {DIGEST}\n",
                front.display()
            )
        );
        assert!(!dir.join("app").exists());
        let _ = fs::remove_dir_all(dir);
    }

    /// `run`と`build`は、同じFILEで同じ要求を送る。フロントエンドは標準入力を`FRONT_LOG`に足してから`eml lir`に渡す。
    #[test]
    fn run_and_build_send_the_same_request() {
        let body = format!(
            "tee -a \"$FRONT_LOG\" | \"{}\" lir",
            env!("CARGO_BIN_EXE_eml")
        );
        let (dir, front) = project("front-same-request", &body);
        let front = front.to_str().unwrap();
        let runtime = fake_runtime(&dir, |text| text);
        let log = |name: &str| -> PathBuf { dir.join(name) };
        let run_log = log("run.log");
        let build_log = log("build.log");
        let run = eml_in(
            &dir,
            &["run", "--front", front, "main.em"],
            &[("FRONT_LOG", &run_log)],
        );
        assert_eq!(
            run.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        eml_in(
            &dir,
            &[
                "build", "--front", front, "--linker", "true", "-o", "app", "main.em",
            ],
            &[
                ("FRONT_LOG", build_log.as_path()),
                ("EML_RUNTIME_DIR", runtime.as_path()),
            ],
        );
        let sent = |path: &Path| fs::read(path).unwrap();
        assert!(!sent(&run_log).is_empty());
        assert!(sent(&run_log) == sent(&build_log), "the requests differ");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn lir_with_errors() {
        refused(
            "front-lir-with-errors",
            "run",
            &format!("{}\necho error >&2\nexit 1", header_and("entry f\\n")),
            "",
            "an answer with errors has LIR",
        );
    }

    /// モジュールのパスでない鍵は、足りない鍵の応答の形の誤りである。位置は標準出力の頭から数える。
    #[test]
    fn not_a_module_path() {
        let body = "missing\nkey 0 \"a b\"\n";
        let eml_cli::seam::FrameError::At { offset, expected } =
            eml_cli::seam::read_missing(body.as_bytes()).unwrap_err()
        else {
            panic!("not an `At` error");
        };
        let offset = offset + eml_cli::seam::header().len();
        refused(
            "front-not-a-module-path",
            "check",
            &header_and("missing\\nkey 0 \"a b\"\\n"),
            "",
            &format!("malformed response: byte {offset}: expected {expected}"),
        );
    }

    /// 自分の標準出力のファイルを消すフロントエンド。バックエンドはそのファイルを読めない。Linuxの`/proc`でファイルを見つける。
    #[cfg(target_os = "linux")]
    #[test]
    fn cannot_read_the_output() {
        let (output, dir, front) = with_front(
            "front-cannot-read",
            "check",
            "rm \"$(readlink /proc/$$/fd/1)\"",
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = format!("error: front end `{}`: cannot read `", front.display());
        assert!(
            stderr.starts_with(&line)
                && stderr.ends_with("/stdout`: No such file or directory (os error 2)\n")
                && stderr.lines().count() == 1,
            "{stderr}"
        );
        assert_eq!(output.status.code(), Some(2));
        let _ = fs::remove_dir_all(dir);
    }
}
