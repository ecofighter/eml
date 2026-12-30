use eml_cli::CompileMode;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use eml_cli::{
    Control, FsProvider, HostRef, Limits, Linker, MemorySource, ModulePath, ModuleSource, Options,
    Outcome, PackageId, Packages, ReadError, Repl, ReplFile, Request, RunConfig, RunFault,
    RuntimeError, Session, SourceLocation, Stop, execute,
};
use eml_diagnostics::{Diagnostic, has_errors};
use eml_heap::{Fault, Host, Opened, Stream};
use eml_io::Clock;
use eml_test_support::{Capture, capture_host};

use crate::common::temp_project;

/// import のないエントリだけのセッション。
fn single(text: &str) -> Session {
    Session::load(&Request::file("a.em", text), &MemorySource(&[]))
}

fn codes(diagnostics: &[Diagnostic]) -> Vec<String> {
    diagnostics.iter().map(|d| d.code.to_string()).collect()
}

fn module_path(segments: &[&str]) -> ModulePath {
    ModulePath(segments.iter().map(|segment| segment.to_string()).collect())
}

#[test]
fn each_stage_collects_the_diagnostics_of_the_stages_before_it() {
    // `nope` は def_map の段の E1001、`h` は型の E2001、`g` は HIR の E1001、`€` は字句の E0001 になる
    let source = MemorySource(&[("Util.em", "")]);
    let text = "import Util (nope)\n\nh : Int\nh = \"s\"\n\nf : Int -> Int\nf x = g x\n€";
    let session = Session::load(&Request::file("a.em", text), &source);
    assert_eq!(codes(&session.def_map().diagnostics), ["E1001", "E0001"]);
    assert_eq!(
        codes(&session.lower().diagnostics),
        ["E1001", "E1001", "E0001"]
    );
    assert_eq!(
        codes(&session.check().diagnostics),
        ["E1001", "E2001", "E1001", "E0001"]
    );
}

#[test]
fn load_with_std_reads_the_given_standard_library() {
    let prelude = format!("{}\npub extra : Int\nextra = 1\n", eml_hir::PRELUDE_SOURCE);
    // SAFETY: P5: 差し替えた標準ライブラリは、埋め込んだものに`extern`でない項目を足しただけである
    let session = unsafe {
        Session::load_with_std(
            &[("Prelude.em", &prelude)],
            &[eml_hir::STD[0], eml_hir::STD[1]],
            &Request::file("a.em", "f : Int\nf = extra"),
            &MemorySource(&[]),
        )
    };
    assert!(session.check().diagnostics.is_empty());
}

/// 使われない `"unused"` を持ち、`s` を2回使うプログラム。
const TWICE: &str = "twice : String -> String\ntwice s =\n  let _ = \"unused\"\n  s ++ s\n\nmain : Unit -> <IO> Unit\nmain () = println (twice \"x\")";

#[test]
fn compile_with_core_until_stops_after_the_named_pass() {
    // translateの直後のCore IRには、optimizeが展開する前の`twice`の呼び出しが残る
    let session = single(TWICE);
    let shown = |last| {
        let compiled = session.compile_with(|input| eml_core_ir::core_until(input, last));
        eml_core_ir::text::write(&eml_test_support::erase_core_origins(
            &compiled.program.unwrap(),
        ))
    };
    assert!(shown(eml_core_ir::Pass::Translate).contains("call twice("));
    assert!(!shown(eml_core_ir::Pass::Optimize).contains("call twice("));
}

#[test]
fn compile_with_lower_until_stops_after_the_named_pass() {
    // contract が使われない `"unused"` を消す。`s` を2回使うので、Perceus の後にだけ `dup` が入る
    let session = single(TWICE);
    let shown = |last| {
        let compiled = session.compile_with(|input| eml_core_ir::lower_until(input, last));
        eml_lir::text::write(&eml_test_support::erase_origins(&compiled.program.unwrap()))
    };
    assert!(!shown(eml_lir::Pass::Contract).contains("\"unused\""));
    assert!(!shown(eml_lir::Pass::Contract).contains("dup"));
    assert!(shown(eml_lir::Pass::Perceus).contains("dup"));
    assert_eq!(
        shown(eml_lir::Pass::Perceus),
        eml_lir::text::write(&eml_test_support::erase_origins(
            &session.compile().program.unwrap().unwrap()
        ))
    );
}

#[test]
fn compile_returns_no_program_when_there_are_errors() {
    let compiled = single("€").compile();
    assert!(has_errors(&compiled.diagnostics));
    assert!(compiled.program.is_none());
}

#[test]
fn compile_returns_a_program_without_errors() {
    let compiled = single("main : Unit -> <IO> Unit\nmain () = ()").compile();
    assert!(compiled.diagnostics.is_empty());
    assert!(compiled.program.is_some());
}

#[test]
fn execute_runs_a_compiled_program() {
    let program = single("main : Unit -> <IO> Unit\nmain () = ()")
        .compile()
        .program
        .unwrap()
        .unwrap();
    let (host, _) = capture_host(std::path::PathBuf::new());
    assert_eq!(
        execute(
            &program,
            &eml_cli::Linked::default(),
            &RunConfig::new(Clock::virtual_time()),
            host,
            Options::default()
        )
        .map(|_| ()),
        Ok(())
    );
}

#[test]
fn compile_reports_a_missing_main() {
    let compiled = single("f : Int -> Int\nf x = x").compile();
    assert_eq!(codes(&compiled.diagnostics), ["E2003"]);
    assert!(compiled.program.is_none());
}

#[test]
fn check_accepts_a_file_without_main() {
    assert!(
        single("f : Int -> Int\nf x = x")
            .check()
            .diagnostics
            .is_empty()
    );
}

#[test]
fn a_session_registers_the_prelude_for_rendering() {
    let session = single("main : Unit -> <IO> Unit\nmain () = println \"x\"");
    assert!(session.check().diagnostics.is_empty());
    let prelude = session.prelude();
    assert_eq!(session.files().path(prelude), "<core>/Prelude.em");
    assert_eq!(session.files().text(prelude), eml_hir::PRELUDE_SOURCE);
    // Prelude の範囲を指す診断を表示しても panic しない
    let label =
        eml_diagnostics::Label::new(prelude, eml_diagnostics::TextRange::empty(0.into()), "here");
    let diagnostic =
        eml_diagnostics::Diagnostic::error(eml_diagnostics::NOT_YET_SUPPORTED, "test", label);
    let rendered = eml_diagnostics::render(&[diagnostic], session.files());
    assert!(rendered.contains("<core>/Prelude.em"));
}

#[test]
fn the_prelude_alone_has_no_diagnostics() {
    assert!(single("").check().diagnostics.is_empty());
}

#[test]
fn user_module_names_leave_out_the_standard_library() {
    let source = MemorySource(&[("Util.em", "")]);
    let session = Session::load(&Request::file("main.em", "import Util\n"), &source);
    assert_eq!(session.module_names().next(), Some("core.Prelude"));
    assert_eq!(
        session.user_module_names().collect::<Vec<_>>(),
        ["Main", "Util"]
    );
}

#[test]
fn a_session_registers_a_dependency_under_the_entry_directory() {
    let source = MemorySource(&[("Report/Csv.em", "x : Int\nx = y")]);
    let session = Session::load(
        &Request::file("app/main.em", "import Report.Csv\n"),
        &source,
    );
    let diagnostics = session.check().diagnostics;
    assert_eq!(codes(&diagnostics), ["E1001"]);
    assert_eq!(
        session.files().path(diagnostics[0].primary.file),
        "app/Report/Csv.em"
    );
    assert_eq!(
        session.files().path(session.entry().unwrap()),
        "app/main.em"
    );
}

#[test]
fn a_missing_main_points_at_the_entry() {
    let source = MemorySource(&[("Util.em", "pub x : Int\nx = 1")]);
    let session = Session::load(&Request::file("app/main.em", "import Util\n"), &source);
    let compiled = session.compile();
    assert_eq!(codes(&compiled.diagnostics), ["E2003"]);
    assert_eq!(
        compiled.diagnostics[0].primary.file,
        session.entry().unwrap()
    );
}

#[test]
fn an_imported_main_does_not_start_the_program() {
    // `main` はエントリのモジュールからだけ探すので、import した `main` があっても E2003 にする (docs/spec/types.md)
    let source = MemorySource(&[("Util.em", "pub main : Unit -> <IO> Unit\nmain () = ()")]);
    let session = Session::load(&Request::file("main.em", "import Util (main)\n"), &source);
    let compiled = session.compile();
    assert_eq!(codes(&compiled.diagnostics), ["E2003"]);
    assert_eq!(
        compiled.diagnostics[0].message,
        "the entry module does not define `main`"
    );
}

#[test]
fn fs_provider_reads_a_module_under_the_root() {
    let dir = temp_project("fs-read", &[("Report/Csv.em", "pub x : Int\nx = 1\n")]);
    let read = FsProvider::new(&dir).read(PackageId::ROOT, &module_path(&["Report", "Csv"]));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(read, Ok("pub x : Int\nx = 1\n".to_string()));
}

#[test]
fn fs_provider_matches_the_case_of_every_segment() {
    let dir = temp_project("fs-case", &[("report/Csv.em", ""), ("Util/csv.em", "")]);
    let provider = FsProvider::new(&dir);
    let directory = provider.read(PackageId::ROOT, &module_path(&["Report", "Csv"]));
    let file = provider.read(PackageId::ROOT, &module_path(&["Util", "Csv"]));
    let missing = provider.read(PackageId::ROOT, &module_path(&["Util", "Json"]));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        directory,
        Err(ReadError::CaseMismatch {
            actual: "report".to_string()
        })
    );
    assert_eq!(
        file,
        Err(ReadError::CaseMismatch {
            actual: "csv.em".to_string()
        })
    );
    assert_eq!(missing, Err(ReadError::NotFound));
}

#[test]
fn a_module_in_a_differently_cased_directory_is_not_found() {
    let dir = temp_project("case", &[("report/Csv.em", "pub x : Int\nx = 1\n")]);
    let session = Session::load(
        &Request::file("main.em", "import Report.Csv\n"),
        &FsProvider::new(&dir),
    );
    std::fs::remove_dir_all(&dir).unwrap();
    let diagnostics = session.check().diagnostics;
    assert_eq!(codes(&diagnostics), ["E1026"]);
    assert_eq!(
        diagnostics[0].message,
        "cannot read module `Report.Csv`: the file is named `report`, and module paths match the case of file names exactly"
    );
}

#[test]
fn a_dependency_that_is_not_utf8_cannot_be_read() {
    let dir = temp_project("utf8", &[]);
    std::fs::write(dir.join("Bad.em"), [0x66, 0x6e, 0xff, 0xfe]).unwrap();
    let session = Session::load(
        &Request::file("main.em", "import Bad\n"),
        &FsProvider::new(&dir),
    );
    std::fs::remove_dir_all(&dir).unwrap();
    let diagnostics = session.check().diagnostics;
    assert_eq!(codes(&diagnostics), ["E1026"]);
    assert_eq!(
        diagnostics[0].message,
        "cannot read module `Bad`: the file is not valid UTF-8"
    );
}

#[test]
fn a_directory_named_like_a_module_file_cannot_be_read() {
    let dir = temp_project("dir-module", &[("Csv.em/x.em", "")]);
    let session = Session::load(
        &Request::file("main.em", "import Csv\n"),
        &FsProvider::new(&dir),
    );
    std::fs::remove_dir_all(&dir).unwrap();
    let diagnostics = session.check().diagnostics;
    assert_eq!(codes(&diagnostics), ["E1026"]);
    assert_eq!(
        diagnostics[0].message,
        "cannot read module `Csv`: it is not a regular file"
    );
}

/// 読み込みは、問い合わせたどの鍵も答えの種類とともに問い合わせた順に記録する (docs/spec/modules.mdの「モジュール」)。
#[test]
fn session_lookups_record_each_key_with_its_answer() {
    let source = MemorySource(&[("Util.em", "")]);
    let session = Session::load(
        &Request::file("main.em", "import Util\nimport Missing\n"),
        &source,
    );
    let lookups: Vec<_> = session
        .lookups()
        .map(|(package, path, answer)| (package, path.dotted(), answer.map_err(Clone::clone)))
        .collect();
    assert_eq!(
        lookups,
        [
            (PackageId::ROOT, "Util".to_string(), Ok(())),
            (
                PackageId::ROOT,
                "Missing".to_string(),
                Err(ReadError::NotFound)
            )
        ]
    );
}

#[test]
fn files_that_are_not_imported_are_not_read() {
    // 根の下の .em をすべて読むのではなく、import をたどる (docs/spec/modules.md)
    let dir = temp_project("unrelated", &[("Broken.em", "€")]);
    let session = Session::load(
        &Request::file("main.em", "f : Int\nf = 1\n"),
        &FsProvider::new(&dir),
    );
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(session.check().diagnostics.is_empty());
}

/// 読み込んだセッションを、別のスレッドに渡して使える (docs/implementation/architecture.md の「CLI と lib API」)。
#[test]
fn session_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Session>();
}

#[test]
fn execute_counts_its_work() {
    let program = single(TWICE).compile().program.unwrap().unwrap();
    let (host, output) = capture_host(std::path::PathBuf::new());
    let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    let stats: eml_cli::RunStats = execute(
        &program,
        &eml_cli::Linked::default(),
        &config,
        host,
        Options::default(),
    )
    .unwrap()
    .stats;
    assert_eq!(output.contents(), "xx\n");
    assert!(stats.string_bytes_copied > 0);
}

/// 確保量の上限は物理メモリの80%で、物理メモリを読めるmacOS、Linux、Windowsでは有限である。
#[test]
fn default_limits_bound_the_memory() {
    let limits = eml_cli::default_limits();
    assert_eq!(limits.max_evv, usize::MAX);
    assert!(limits.max_bytes > 0);
    assert!(limits.max_bytes < usize::MAX);
}

/// `eml run`の既定のrunはworkerを1つだけ持つ。
#[test]
fn default_limits_run_one_worker() {
    assert_eq!(eml_cli::default_limits().workers, 1);
}

/// REPL の確保量の上限は `eml run` の半分 (物理メモリの 40%) である。回復が古いヒープと写しを同時に持っても、
/// `eml run` と同じ 80% に収めるため (docs/spec/repl.md の「コマンドライン」)。
#[test]
fn repl_limits_leave_room_for_recovery() {
    let run = eml_cli::default_limits();
    let repl = eml_cli::repl_limits();
    assert_eq!(repl.max_evv, usize::MAX);
    assert!(repl.max_bytes > 0);
    assert_eq!(repl.max_bytes * 2, run.max_bytes);
}

/// REPL は `par` の子を別の worker に置かない。取り消しと回復の規則を1つのヒープで保つためで、`--workers` も持たない
/// (docs/spec/repl.md の「コマンドライン」)。ライブラリの既定も 1 である。
#[test]
fn repl_limits_run_one_worker() {
    assert_eq!(eml_cli::repl_limits().workers, 1);
    assert_eq!(eml_cli::default_limits().workers, 1);
}

/// REPLでは、Cの記号の名前空間はセッションに1つである。前の入力がlibmにつないだ`copysign`は、後の入力が先に
/// libcを書いても、libcの`copysign`に替わらないので、セッションは壊れない (docs/spec/native.mdの「ライブラリと記号」)。
/// glibcでは`copysign`がlibmにもlibcにもあるので、Linuxだけで確かめる。
#[cfg(target_os = "linux")]
#[test]
fn a_later_input_does_not_rebind_a_c_symbol() {
    const A: &str =
        "link on linux \"libm.so.6\"\n\npub extern \"C\" pure copysign : Float -> Float -> Float\n";
    const B: &str = "link on linux \"libc.so.6\"\n\npub extern \"C\" pure llabs : Int -> Int\n";
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::with_source(
            &RunConfig::new(Clock::virtual_time()),
            Box::new(MemorySource(&[("A.em", A), ("B.em", B)])),
        );
        assert_eq!(console.eval("import A").0, Outcome::Accepted);
        assert_eq!(console.eval("import B").0, Outcome::Accepted);
        let first = console.eval("A.copysign 1.0 (0.0 - 2.0)");
        assert_eq!((first.0, first.1.as_str()), (Outcome::Accepted, "-1.0\n"));
        let second = console.eval("B.llabs (0 - 3) + (if A.copysign 1.0 2.0 > 0.0 then 1 else 0)");
        assert_eq!((second.0, second.1.as_str()), (Outcome::Accepted, "4\n"));
        let third = console.eval("1 + 1");
        assert_eq!((third.0, third.1.as_str()), (Outcome::Accepted, "2\n"));
    })
    .unwrap();
}

/// 前の入力がプロセスの範囲から引いた記号も、後の入力がその記号を持つライブラリを書いても替わらない
/// (docs/spec/native.mdの「ライブラリと記号」)。glibcでは`copysign`がlibcにもあるので、Linuxだけで確かめる。
#[cfg(target_os = "linux")]
#[test]
fn a_later_input_does_not_rebind_a_c_symbol_found_in_the_process() {
    const A: &str = "pub extern \"C\" pure copysign : Float -> Float -> Float\n";
    const B: &str =
        "link on linux \"libc.so.6\"\n\npub extern \"C\" pure copysign : Float -> Float -> Float\n";
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::with_source(
            &RunConfig::new(Clock::virtual_time()),
            Box::new(MemorySource(&[("A.em", A), ("B.em", B)])),
        );
        assert_eq!(console.eval("import A").0, Outcome::Accepted);
        let first = console.eval("A.copysign 1.0 (0.0 - 2.0)");
        assert_eq!((first.0, first.1.as_str()), (Outcome::Accepted, "-1.0\n"));
        assert_eq!(console.eval("import B").0, Outcome::Accepted);
        let second = console.eval("B.copysign 1.0 (0.0 - 2.0)");
        assert_eq!((second.0, second.1.as_str()), (Outcome::Accepted, "-1.0\n"));
        let third = console.eval("1 + 1");
        assert_eq!((third.0, third.1.as_str()), (Outcome::Accepted, "2\n"));
    })
    .unwrap();
}

/// 入力ごとの表示を読むための、`Repl` と出力の組。
struct Console {
    repl: Repl,
    out: Capture,
    read: usize,
}

impl Console {
    fn new(config: &RunConfig) -> Console {
        Console::with_source(config, Box::new(MemorySource(&[])))
    }

    fn with_source(config: &RunConfig, source: Box<dyn ModuleSource + Send>) -> Console {
        let (host, out) = capture_host(Default::default());
        Console {
            repl: Repl::new(config, Packages::single(""), source, host),
            out,
            read: 0,
        }
    }

    /// 入力を評価し、結果と、その入力の表示と、診断の番号を返す。
    fn eval(&mut self, text: &str) -> (Outcome, String, Vec<String>) {
        let evaluated = self.repl.eval(text);
        let all = self.out.contents();
        let output = all[self.read..].to_string();
        self.read = all.len();
        (evaluated.outcome, output, codes(&evaluated.diagnostics))
    }
}

#[test]
fn a_rejected_input_leaves_the_session_unchanged() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        assert_eq!(
            console.eval("bad : Int -> <Panic> Int\nbad x = x + \"s\""),
            (Outcome::Rejected, String::new(), vec!["E2001".to_string()])
        );
        assert_eq!(console.eval("bad 1").2, ["E1001"]);
    })
    .unwrap();
}

/// LIRの上限を超える入力は断り、セッションは変わらない(docs/spec/repl.mdの「結果の表示」)。
#[test]
fn an_input_over_a_limit_leaves_the_session_unchanged() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        assert_eq!(console.eval("let x = 1").0, Outcome::Accepted);
        let elements = vec!["x"; eml_lir::MAX_LIST + 1].join(", ");
        let refused = console.eval(&format!("let t = ({elements})"));
        let Outcome::OverLimit(error) = refused.0 else {
            panic!("{:?}", refused.0);
        };
        assert!(error.to_string().contains("has at most 32768"), "{error}");
        assert_eq!(console.eval("t").2, ["E1001"]);
        assert_eq!(console.eval("x").1, "1\n");
    })
    .unwrap();
}

#[test]
fn diagnostics_point_into_the_files_of_their_evaluation() {
    eml_cli::on_the_run_thread(|| {
        let (host, _) = capture_host(Default::default());
        let mut repl = Repl::new(
            &RunConfig::new(Clock::virtual_time()),
            Packages::single(""),
            Box::new(MemorySource(&[])),
            host,
        );
        assert_eq!(repl.eval("1 + 1").outcome, Outcome::Accepted);
        let evaluated = repl.eval("nope");
        let primary = &evaluated.diagnostics[0].primary;
        assert_eq!(evaluated.files.path(primary.file), "<input 2>");
    })
    .unwrap();
}

#[test]
fn an_input_of_only_comments_does_nothing() {
    eml_cli::on_the_run_thread(|| {
        let (host, _) = capture_host(Default::default());
        let mut repl = Repl::new(
            &RunConfig::new(Clock::virtual_time()),
            Packages::single(""),
            Box::new(MemorySource(&[])),
            host,
        );
        assert_eq!(repl.eval("").outcome, Outcome::Empty);
        assert_eq!(repl.eval("-- a note").outcome, Outcome::Empty);
        // 空の入力は番号を進めないので、次の入力が1番になる
        let evaluated = repl.eval("nope");
        let primary = &evaluated.diagnostics[0].primary;
        assert_eq!(evaluated.files.path(primary.file), "<input 1>");
    })
    .unwrap();
}

/// 止める理由のビットは `eval` の始めに下りる (docs/spec/object-model.md の「実行の制御」)。
#[test]
fn each_input_clears_the_stop_bits() {
    eml_cli::on_the_run_thread(|| {
        let control = Arc::new(Control::new(Limits::default()));
        let config = RunConfig::new(Clock::virtual_time()).with_control(Arc::clone(&control));
        let mut console = Console::new(&config);
        control.interrupt();
        assert_eq!(console.eval("1 + 2").1, "3\n");
    })
    .unwrap();
}

/// 確保量の上限で止まると `MEMORY` のビットが残る。`()` は何も確保しないが、`entry$` の呼び出しの安全点を通るので、
/// ビットが残っていれば止まる。回復が古いヒープのページを `Control` に戻すので、その後に新しいページの要る入力も
/// 上限で止まらない (docs/spec/object-model.md の「実行の制御」)。
#[test]
fn the_session_continues_after_the_memory_limit() {
    eml_cli::on_the_run_thread(|| {
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let control = Arc::new(Control::new(Limits {
                max_bytes: 1 << 22,
                ..Limits::default()
            }));
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_control(control);
            let mut console = Console::new(&config);
            let build = "build : Int -> List Int -> <Panic> List Int\n\
                         build n acc = if n == 0 then acc else build (n - 1) (n :: acc)";
            assert_eq!(console.eval(build).0, Outcome::Accepted);
            let (outcome, _, _) = console.eval("let big = build 1000000 []");
            let Outcome::Failed(error) = outcome else {
                panic!("expected the memory limit, got {outcome:?} (mode = {mode:?})");
            };
            assert!(
                error
                    .to_string()
                    .starts_with("the memory limit is exceeded"),
                "{error}"
            );
            assert_eq!(console.eval("()").0, Outcome::Accepted, "mode = {mode:?}");
            assert_eq!(
                console.eval("let kept = build 50000 []").0,
                Outcome::Accepted,
                "mode = {mode:?}"
            );
            assert_eq!(console.repl.close().leaks, None);
        }
    })
    .unwrap();
}

#[test]
fn close_finds_no_leaks_after_clean_inputs() {
    eml_cli::on_the_run_thread(|| {
        let mut console =
            Console::new(&RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug));
        for input in [
            "pair : Int -> (Int, String)\npair n = (n, \"x\")",
            "let p = pair 1",
            "p",
            "let q = [p, p]",
            "q",
        ] {
            assert_eq!(console.eval(input).0, Outcome::Accepted, "{input}");
        }
        assert_eq!(console.repl.close().leaks, None);
    })
    .unwrap();
}

/// テストの間に中身を書き換えられる `ModuleSource`。
#[derive(Clone, Default)]
struct Changing(Arc<Mutex<Vec<(String, String)>>>);

impl Changing {
    fn set(&self, path: &str, text: &str) {
        let mut files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        files.retain(|(file, _)| file != path);
        files.push((path.to_string(), text.to_string()));
    }
}

impl ModuleSource for Changing {
    fn read(&self, _: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        let files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        files
            .iter()
            .find(|(file, _)| *file == path.file_path())
            .map(|(_, text)| text.clone())
            .ok_or(ReadError::NotFound)
    }
}

/// 読み直すと、同じ名前の関数が違うコードになるので、最初に読んだテキストを使い続ける
/// (docs/spec/modules.md の「REPL のセッション」)。
#[test]
fn an_imported_module_keeps_the_text_read_first() {
    eml_cli::on_the_run_thread(|| {
        let source = Changing::default();
        source.set("Util.em", "pub v : Int\nv = 1");
        let mut console = Console::with_source(
            &RunConfig::new(Clock::virtual_time()),
            Box::new(source.clone()),
        );
        assert_eq!(console.eval("import Util").0, Outcome::Accepted);
        assert_eq!(console.eval("Util.v").1, "1\n");
        source.set("Util.em", "pub v : Int\nv = 2");
        assert_eq!(console.eval("Util.v").1, "1\n");
    })
    .unwrap();
}

/// 受け付けなかった入力が読んだものは、キャッシュに残さない。
#[test]
fn a_rejected_import_reads_the_module_again() {
    eml_cli::on_the_run_thread(|| {
        let source = Changing::default();
        let mut console = Console::with_source(
            &RunConfig::new(Clock::virtual_time()),
            Box::new(source.clone()),
        );
        assert_eq!(console.eval("import Later").2, ["E1026"]);
        source.set("Later.em", "pub w : Int\nw = 7");
        assert_eq!(console.eval("import Later").0, Outcome::Accepted);
        assert_eq!(console.eval("Later.w").1, "7\n");
    })
    .unwrap();
}

/// 警告は、受け付けたときに一度だけ返す。セッション全体を入力ごとに検査し直すので、前の入力の警告も毎回出るため。
#[test]
fn a_warning_is_reported_once() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        let (outcome, _, codes) =
            console.eval("f : Int -> Int\nf x = match x with\n  | _ -> 0\n  | 1 -> 1");
        assert_eq!(
            (outcome, codes),
            (Outcome::Accepted, vec!["E4004".to_string()])
        );
        assert_eq!(
            console.eval("f 3"),
            (Outcome::Accepted, "0\n".to_string(), vec![])
        );
    })
    .unwrap();
}

/// handler の中で実行時エラーが起きても、evv が空に戻り、次の入力のエフェクトが正しく動く
/// (docs/spec/lir.md の「追記」)。
#[test]
fn a_runtime_error_inside_a_handler_leaves_no_handler_behind() {
    eml_cli::on_the_run_thread(|| {
        for config in [
            RunConfig::new(Clock::virtual_time()),
            RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug),
        ] {
            let mut console = Console::new(&config);
            let (outcome, _, codes) = console.eval("effect Counter where\n  tick : Unit -> Int");
            assert_eq!(outcome, Outcome::Accepted, "{codes:?}");
            let (outcome, _, _) =
                console.eval("handle 1 / (tick () - 5) with\n  | ctl tick () k -> k 5");
            assert!(matches!(outcome, Outcome::Failed(_)), "{outcome:?}");
            // evv が残っていれば、表示の後の終わりの確かめで `Broken` になる
            let (outcome, output, codes) =
                console.eval("handle tick () + tick () with\n  | ctl tick () k -> k 2");
            assert_eq!(outcome, Outcome::Accepted, "{codes:?}");
            assert_eq!(output, "4\n");
        }
    })
    .unwrap();
}

/// 実行時エラーの前に書いた表示は、エラーより前に host に届く。
#[test]
fn output_before_a_runtime_error_is_flushed() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        let (outcome, _, codes) = console
            .eval("boom : Unit -> <IO, Panic> Int\nboom () =\n  println \"before\"\n  1 / 0");
        assert_eq!(outcome, Outcome::Accepted, "{codes:?}");
        let (outcome, output, _) = console.eval("boom ()");
        assert!(matches!(outcome, Outcome::Failed(_)), "{outcome:?}");
        assert_eq!(output, "before\n");
    })
    .unwrap();
}

/// 入力を 100 個重ねても、どの入力も前の束縛を正しく読む。入力ごとに全体を検査し直す費用の目安でもある。
#[test]
fn a_hundred_inputs_keep_every_binding() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        for n in 1..=100 {
            let (outcome, _, codes) = console.eval(&format!("let x{n} = {n}"));
            assert_eq!(outcome, Outcome::Accepted, "{codes:?}");
        }
        let sum = (1..=100)
            .map(|n| format!("x{n}"))
            .collect::<Vec<_>>()
            .join(" + ");
        assert_eq!(console.eval(&sum).1, "5050\n");
    })
    .unwrap();
}

/// 多バイトの文字を含む文字列を束縛し、表示できる。
#[test]
fn multibyte_text_round_trips() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        assert_eq!(console.eval("let s = \"日本語\"").0, Outcome::Accepted);
        assert_eq!(console.eval("s").1, "\"日本語\"\n");
    })
    .unwrap();
}

/// 出力を集め、腕を立てた後の最初の行で割り込みを立てる Host。入力を流している途中に Ctrl-C が来たときを表す。
struct Interrupting {
    control: Arc<Control>,
    armed: AtomicBool,
    out: Mutex<String>,
}

impl Host for Interrupting {
    fn write_line(&self, _: Stream, line: &str) -> io::Result<()> {
        if self.armed.swap(false, Ordering::SeqCst) {
            self.control.interrupt();
        }
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        out.push_str(line);
        out.push('\n');
        Ok(())
    }

    fn write(&self, _: Stream, bytes: &[u8]) -> io::Result<()> {
        if self.armed.swap(false, Ordering::SeqCst) {
            self.control.interrupt();
        }
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        out.push_str(&String::from_utf8_lossy(bytes));
        Ok(())
    }

    fn flush(&self) -> io::Result<()> {
        Ok(())
    }

    fn open(&self, _: &str) -> io::Result<Opened> {
        Err(io::ErrorKind::NotFound.into())
    }
}

/// 出力し続ける入力を途中で割り込むと、その入力は割り込まれた `Failed` になる。回復が根の値を写し、スタックに
/// 残った物体を捨てるので、前の束縛は読め、検査モードの `close` はリークを報告しない
/// (docs/spec/lir.md の「追記」)。
#[test]
fn an_interrupted_input_fails_and_the_session_continues() {
    eml_cli::on_the_run_thread(|| {
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let control = Arc::new(Control::new(Limits::default()));
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_control(Arc::clone(&control));
            let host = Arc::new(Interrupting {
                control,
                armed: AtomicBool::new(false),
                out: Mutex::new(String::new()),
            });
            let mut repl = Repl::new(
                &config,
                Packages::single(""),
                Box::new(MemorySource(&[])),
                HostRef::new(host.clone()),
            );
            for input in [
                "let kept = [1, 2, 3]",
                "forever : List Int -> <IO> Unit\nforever xs =\n  println \"line\"\n  forever (1 :: xs)",
            ] {
                assert_eq!(repl.eval(input).outcome, Outcome::Accepted, "{input}");
            }
            host.armed.store(true, Ordering::SeqCst);
            let outcome = repl.eval("forever []").outcome;
            let Outcome::Failed(error) = outcome else {
                panic!("expected an interrupt, got {outcome:?} (mode = {mode:?})");
            };
            assert!(error.interrupted(), "{error}");
            host.out.lock().unwrap().clear();
            assert_eq!(repl.eval("kept").outcome, Outcome::Accepted);
            assert_eq!(*host.out.lock().unwrap(), "[1, 2, 3]\n");
            assert_eq!(repl.close().leaks, None, "mode = {mode:?}");
        }
    })
    .unwrap();
}

/// 手放されると数を足す読み手。`FileIn` が閉じたことを数で確かめる。
struct CountedReader {
    inner: io::Cursor<Vec<u8>>,
    drops: Arc<AtomicUsize>,
}

impl io::Read for CountedReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

impl Drop for CountedReader {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}

/// `open` で割り込みを立て、手放された回数を数える読み手を返す Host。ファイルを開いた直後に Ctrl-C が来たときを表す。
struct InterruptingOpen {
    control: Arc<Control>,
    drops: Arc<AtomicUsize>,
}

impl Host for InterruptingOpen {
    fn write_line(&self, _: Stream, _: &str) -> io::Result<()> {
        Ok(())
    }

    fn write(&self, _: Stream, _: &[u8]) -> io::Result<()> {
        Ok(())
    }

    fn flush(&self) -> io::Result<()> {
        Ok(())
    }

    fn open(&self, _: &str) -> io::Result<Opened> {
        self.control.interrupt();
        Ok(Opened {
            reader: Box::new(CountedReader {
                inner: io::Cursor::new(b"abc".to_vec()),
                drops: Arc::clone(&self.drops),
            }),
            size: Some(3),
        })
    }
}

/// 割り込みで止まった入力が開いた `FileIn` は、`eval` から戻った時点で閉じていて、検査モードの `close` もリークを
/// 報告しない。`FileIn.read_all` の中で止まったとき (`Extern` の誤り) も、`FileIn` を渡す呼び出しの安全点で止まったときも、
/// `FileIn` は失敗した実行のスタックに残り、回復が古いヒープを捨てるときに破棄処理が閉じる。`read_all` は `FileIn` を
/// 借りるので、誤りでも手放さない (docs/spec/object-model.md の「セッションの根」)。
#[test]
fn a_file_left_open_by_an_interrupt_is_closed_by_recovery() {
    eml_cli::on_the_run_thread(|| {
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let control = Arc::new(Control::new(Limits::default()));
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_control(Arc::clone(&control));
            let drops = Arc::new(AtomicUsize::new(0));
            let host = InterruptingOpen {
                control,
                drops: Arc::clone(&drops),
            };
            let mut repl = Repl::new(
                &config,
                Packages::single(""),
                Box::new(MemorySource(&[])),
                HostRef::new(Arc::new(host)),
            );
            for input in [
                "import std.FileIn\nkeep : Int -> FileIn.FileIn -> <Panic> FileIn.FileIn\nkeep n f = if n > 0 then keep (n - 1) f else f",
                "import std.FileIn\nread : Unit -> <IO> String\nread () =\n  let f = FileIn.open \"a.txt\"\n  \
                 let (text, f) = FileIn.read_all f\n  FileIn.close f\n  text",
                "import std.FileIn\nread_kept : Unit -> <IO, Panic> String\nread_kept () =\n  let f = keep 0 (FileIn.open \"a.txt\")\n  \
                 let (text, f) = FileIn.read_all f\n  FileIn.close f\n  text",
            ] {
                let evaluated = repl.eval(input);
                assert_eq!(
                    evaluated.outcome,
                    Outcome::Accepted,
                    "{input}: {:?}",
                    codes(&evaluated.diagnostics)
                );
            }
            let mut interrupted = |input: &str| {
                let outcome = repl.eval(input).outcome;
                let Outcome::Failed(error) = outcome else {
                    panic!("expected an interrupt, got {outcome:?} (mode = {mode:?})");
                };
                assert!(error.interrupted(), "{error}");
                error
            };
            let error = interrupted("read ()");
            assert!(
                matches!(
                    error,
                    RuntimeError::Fault {
                        fault: RunFault::Extern(Fault::Stopped(Stop::Interrupted)),
                        ..
                    }
                ),
                "{error:?}"
            );
            assert_eq!(drops.load(Ordering::SeqCst), 1, "mode = {mode:?}");
            let error = interrupted("read_kept ()");
            assert!(
                matches!(
                    error,
                    RuntimeError::Fault {
                        fault: RunFault::Stopped(Stop::Interrupted),
                        ..
                    }
                ),
                "{error:?}"
            );
            assert_eq!(drops.load(Ordering::SeqCst), 2, "mode = {mode:?}");
            assert_eq!(repl.close().leaks, None, "mode = {mode:?}");
        }
    })
    .unwrap();
}

/// `read` で割り込みを立てる読み込み先。前端の検査の間に Ctrl-C が来たときを表す。
struct InterruptingSource {
    control: Arc<Control>,
}

impl ModuleSource for InterruptingSource {
    fn read(&self, _: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        self.control.interrupt();
        if path.0 == ["Util"] {
            Ok("pub two : Int -> <Panic> Int\ntwo x = x + 2\n".to_string())
        } else {
            Err(ReadError::NotFound)
        }
    }
}

/// 実行を始める前に立った割り込みは、入力の種類によらず入力を取り消す。定義だけの入力も受け付けないので、後の入力から
/// その関数は見えない (docs/spec/repl.md の「割り込み」)。止める語を読むのは `load` の前の1か所で、式の入力も同じ所を
/// 通る。式の入力は import を持てず、前端の検査の間に割り込みを立てる決まった道がないので、定義の入力で確かめる。
#[test]
fn an_interrupt_before_the_run_cancels_the_input() {
    eml_cli::on_the_run_thread(|| {
        let control = Arc::new(Control::new(Limits::default()));
        let config = RunConfig::new(Clock::virtual_time()).with_control(Arc::clone(&control));
        let mut console = Console::with_source(&config, Box::new(InterruptingSource { control }));
        assert_eq!(
            console.eval("import Util\none : Int -> <Panic> Int\none x = Util.two x - 1"),
            (Outcome::Interrupted, String::new(), vec![])
        );
        assert_eq!(console.eval("one 1").2, ["E1001"]);
    })
    .unwrap();
}

/// 下の回復のテストが使う定義。`build` も `total` も末尾呼び出しなので、長いリストでもスタックが
/// 伸びない。
const BUILD: &str = "build : Int -> List Int -> <Panic> List Int\n\
                     build n acc = if n == 0 then acc else build (n - 1) (n :: acc)";
const TOTAL: &str = "total : List Int -> Int -> <Panic> Int\n\
                     total xs acc = match xs with\n  | [] -> acc\n  | x :: rest -> total rest (acc + x)";
/// 引数を左から評価するので、`1 / 0` で止まるときに作ったリストがスタックに残る。回復しなければ検査モードの `close`
/// がそれをリークとして報告する。
const HOLDING: &str = "total (build 100 []) (1 / 0)";

/// 2つのモードの `Console` に `inputs` を流し、どれも受け付けられることを確かめる。
fn consoles_with(inputs: &[&str]) -> Vec<(Console, Arc<Control>, CompileMode)> {
    [CompileMode::Debug, CompileMode::Release]
        .into_iter()
        .map(|mode| {
            let control = Arc::new(Control::new(Limits::default()));
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_control(Arc::clone(&control));
            let mut console = Console::new(&config);
            for input in inputs {
                let (outcome, _, codes) = console.eval(input);
                assert_eq!(outcome, Outcome::Accepted, "{input}: {codes:?}");
            }
            (console, control, mode)
        })
        .collect()
}

fn assert_failed(console: &mut Console, input: &str) {
    let (outcome, _, _) = console.eval(input);
    assert!(
        matches!(outcome, Outcome::Failed(_)),
        "{input}: {outcome:?}"
    );
}

/// 失敗する入力を続けても、前の束縛は正しく読め、確保量は増えない。回復が毎回古いヒープのページを `Control` に
/// 戻す (docs/spec/object-model.md の「回復」)。
#[test]
fn repeated_failures_keep_the_bindings_and_the_memory() {
    eml_cli::on_the_run_thread(|| {
        for (mut console, control, mode) in
            consoles_with(&[BUILD, TOTAL, "let kept = build 1000 []"])
        {
            let fail = "total (build 20000 []) (1 / 0)";
            assert_failed(&mut console, fail);
            let after_first = control.bytes();
            for _ in 0..30 {
                assert_failed(&mut console, fail);
            }
            assert!(
                control.bytes() <= after_first,
                "{} > {after_first} (mode = {mode:?})",
                control.bytes()
            );
            assert_eq!(console.eval("total kept 0").1, "500500\n");
            assert_eq!(console.repl.close().leaks, None, "mode = {mode:?}");
        }
    })
    .unwrap();
}

/// 回復は根から届く物体を明示のスタックでたどるので、長いリストの根でも Rust のスタックが溢れない
/// (docs/spec/object-model.md の「回復」)。
#[test]
fn a_long_list_survives_recovery() {
    eml_cli::on_the_run_thread(|| {
        for (mut console, _, mode) in consoles_with(&[BUILD, TOTAL, "let xs = build 200000 []"]) {
            assert_failed(&mut console, HOLDING);
            assert_eq!(
                console.eval("total xs 0").1,
                "20000100000\n",
                "mode = {mode:?}"
            );
            assert_eq!(console.repl.close().leaks, None, "mode = {mode:?}");
        }
    })
    .unwrap();
}

/// 2つの根が同じ物体を指していても、回復はそれを1つだけ写し、どちらの根からも同じ値が読める
/// (docs/spec/object-model.md の「回復」)。
#[test]
fn objects_shared_between_roots_survive_recovery() {
    eml_cli::on_the_run_thread(|| {
        for (mut console, _, mode) in
            consoles_with(&[BUILD, TOTAL, "let a = [1, 2, 3]", "let b = (a, a)"])
        {
            assert_failed(&mut console, HOLDING);
            assert_eq!(console.eval("b").1, "([1, 2, 3], [1, 2, 3])\n");
            assert_eq!(console.eval("a").1, "[1, 2, 3]\n");
            assert_eq!(console.repl.close().leaks, None, "mode = {mode:?}");
        }
    })
    .unwrap();
}

/// 失敗した `let` の後も、同じ名前を束縛し直して読め、`close` はリークを報告しない
/// (docs/spec/object-model.md の「セッションの根」)。
#[test]
fn a_failed_let_leaves_no_leak() {
    eml_cli::on_the_run_thread(|| {
        for (mut console, _, mode) in consoles_with(&[BUILD, TOTAL]) {
            assert_failed(&mut console, "let x = total (build 10 []) (1 / 0)");
            assert_failed(&mut console, "let x = 1 / 0");
            assert_eq!(console.eval("let x = build 3 []").0, Outcome::Accepted);
            assert_eq!(console.eval("x").1, "[1, 2, 3]\n");
            assert_eq!(console.repl.close().leaks, None, "mode = {mode:?}");
        }
    })
    .unwrap();
}

/// 余りの容量を持つ文字列 (補間が作る) と `BigInt` の根も、回復の後に同じ値が読める
/// (docs/spec/object-model.md の「種類」)。
#[test]
fn strings_and_big_integers_survive_recovery() {
    eml_cli::on_the_run_thread(|| {
        for (mut console, _, mode) in consoles_with(&[
            BUILD,
            TOTAL,
            "let n = 4611686018427387903 + 1",
            "let s = \"日本語 \\{n} 文字\"",
        ]) {
            assert_failed(&mut console, HOLDING);
            assert_eq!(console.eval("n").1, "4611686018427387904\n");
            assert_eq!(console.eval("s").1, "\"日本語 4611686018427387904 文字\"\n");
            assert_eq!(console.repl.close().leaks, None, "mode = {mode:?}");
        }
    })
    .unwrap();
}

/// `:load` のファイルの診断は、ファイルのパスを指す (docs/spec/repl.md の「ファイルの読み込み」)。
#[test]
fn a_file_reports_its_errors_under_its_path() {
    eml_cli::on_the_run_thread(|| {
        let (host, _) = capture_host(Default::default());
        let (_, evaluated) = Repl::with_file(
            &RunConfig::new(Clock::virtual_time()),
            ReplFile::single("app/main.em", "f : Int\nf = nope\n"),
            Box::new(MemorySource(&[])),
            host,
            Linker::new(Vec::new()),
        );
        assert_eq!(evaluated.outcome, Outcome::Rejected);
        let paths: Vec<&str> = evaluated
            .diagnostics
            .iter()
            .map(|d| evaluated.files.path(d.primary.file))
            .collect();
        assert_eq!(paths, ["app/main.em"]);
    })
    .unwrap();
}

#[test]
fn an_empty_file_leaves_an_empty_session() {
    eml_cli::on_the_run_thread(|| {
        let (host, _) = capture_host(Default::default());
        let (_, evaluated) = Repl::with_file(
            &RunConfig::new(Clock::virtual_time()),
            ReplFile::single("empty.em", "-- nothing\n"),
            Box::new(MemorySource(&[])),
            host,
            Linker::new(Vec::new()),
        );
        assert_eq!(evaluated.outcome, Outcome::Empty);
        assert!(evaluated.diagnostics.is_empty());
    })
    .unwrap();
}

/// 2つ目以降の入力も、ファイルをファイルとして読み直す。ファイルの関数の実行時エラーはファイルのパスを指し、ファイルの
/// 警告は繰り返さない (spec の C1)。
#[test]
fn later_inputs_keep_the_file_path_and_its_warnings_once() {
    eml_cli::on_the_run_thread(|| {
        let file =
            "half : Int -> <Panic> Int\nhalf n = match n with\n  | x -> 10 / x\n  | 0 -> 0\n";
        let (host, _) = capture_host(Default::default());
        let (mut repl, evaluated) = Repl::with_file(
            &RunConfig::new(Clock::virtual_time()),
            ReplFile::single("lib/half.em", file),
            Box::new(MemorySource(&[])),
            host,
            Linker::new(Vec::new()),
        );
        assert_eq!(evaluated.outcome, Outcome::Accepted);
        assert_eq!(codes(&evaluated.diagnostics), ["E4004"]);
        let evaluated = repl.eval("half 0");
        assert_eq!(codes(&evaluated.diagnostics), Vec::<String>::new());
        let Outcome::Failed(error) = evaluated.outcome else {
            panic!("a runtime error: {:?}", evaluated.outcome);
        };
        assert!(error.to_string().contains("lib/half.em:3:"), "{error}");
    })
    .unwrap();
}

/// ファイルを受け付けなかったセッションでも、後の入力はファイルを import できない。
#[test]
fn a_rejected_file_still_cannot_be_imported() {
    eml_cli::on_the_run_thread(|| {
        let (host, _) = capture_host(Default::default());
        let (mut repl, evaluated) = Repl::with_file(
            &RunConfig::new(Clock::virtual_time()),
            ReplFile::single("Tool.em", "f : Int\nf = nope\n"),
            Box::new(MemorySource(&[("Tool.em", "pub g : Int\ng = 1\n")])),
            host,
            Linker::new(Vec::new()),
        );
        assert_eq!(evaluated.outcome, Outcome::Rejected);
        assert!(codes(&repl.eval("import Tool").diagnostics).contains(&"E1030".to_string()));
    })
    .unwrap();
}

/// import を読む間に割り込まれたファイルは受け付けず、セッションは空のままである。
#[test]
fn an_interrupted_file_is_not_accepted() {
    eml_cli::on_the_run_thread(|| {
        let control = Arc::new(Control::new(Limits::default()));
        let config = RunConfig::new(Clock::virtual_time()).with_control(Arc::clone(&control));
        let (host, _) = capture_host(Default::default());
        let (mut repl, evaluated) = Repl::with_file(
            &config,
            ReplFile::single(
                "main.em",
                "import Util\none : Int -> <Panic> Int\none x = Util.two x - 1\n",
            ),
            Box::new(InterruptingSource { control }),
            host,
            Linker::new(Vec::new()),
        );
        assert_eq!(evaluated.outcome, Outcome::Interrupted);
        assert_eq!(codes(&repl.eval("one 1").diagnostics), ["E1001"]);
    })
    .unwrap();
}

/// `:type` は入力を受け付けず、番号を進めない。後で定義し直した item の古いバージョンの番号は、受け付けた入力の番号のままである。
#[test]
fn type_of_neither_accepts_nor_numbers_its_question() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        console.eval("data Shape = | Circle");
        console.eval("let s = Circle");
        let typed = console.repl.type_of("s");
        assert_eq!(typed.ty.as_deref(), Some("Shape"));
        assert_eq!(console.repl.type_of("data X = | X").ty, None);
        console.eval("data Shape = | Square");
        assert_eq!(console.repl.type_of("s").ty.as_deref(), Some("Shape#1"));
        // 問い合わせは受け付けないので、名前は残らない
        console.repl.type_of("let t = 1 in t");
        assert_eq!(console.eval("t").2, ["E1001"]);
    })
    .unwrap();
}

/// `:type` は問い合わせた型の row 変数を残す。
#[test]
fn type_of_keeps_the_row_variables_of_the_queried_type() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        assert_eq!(console.eval("import std.List").0, Outcome::Accepted);
        assert_eq!(
            console.repl.type_of("fn f -> f ()").ty.as_deref(),
            Some("(Unit -> <e> a) -> <e> a")
        );
        assert_eq!(
            console.repl.type_of("fn f x -> List.map f x").ty.as_deref(),
            Some("(a -> <e> b) -> List a -> <e> List b")
        );
        // 途中のラムダやローカル関数の row も、問い合わせの型の変数から外側へたどって残す
        assert_eq!(
            console
                .repl
                .type_of("fn f xs -> List.map (fn x -> f x) xs")
                .ty
                .as_deref(),
            Some("(a -> <e> b) -> List a -> <e> List b")
        );
        for text in [
            "fn g -> (fn () -> g ()) ()",
            "fn g -> (let run h = h () in run g)",
            "fn g -> (let w = fn () -> g () in w ())",
        ] {
            assert_eq!(
                console.repl.type_of(text).ty.as_deref(),
                Some("(Unit -> <e> a) -> <e> a"),
                "{text}"
            );
        }
    })
    .unwrap();
}

/// 自分の handler の中で自分を呼ぶローカル関数の row は、問い合わせの型に現れても閉じる。開いたままでは包含が誤りに
/// なるためである (docs/spec/types.md の「REPL の入力」)。
#[test]
fn type_of_closes_the_row_of_a_self_call_under_its_own_handler() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        let (outcome, _, defined) = console.eval("effect Ask where\n  ask : Unit -> Int");
        assert_eq!(outcome, Outcome::Accepted, "{defined:?}");
        let typed = console.repl.type_of(
            "let go k = if k == 0 then 0 else ask () + (handle go (k - 1) with | fn ask () -> 1) in go",
        );
        assert_eq!(codes(&typed.diagnostics), Vec::<String>::new());
        assert_eq!(typed.ty.as_deref(), Some("Int -> <Ask, Panic> Int"));
    })
    .unwrap();
}

/// 後で報告する誤り (線形性) だけの問い合わせでも、型を返さない。
#[test]
fn type_of_returns_no_type_when_any_error_is_found() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        assert_eq!(console.eval("import std.FileIn").0, Outcome::Accepted);
        let typed = console.repl.type_of("let f = FileIn.open \"x\" in (f, f)");
        assert!(has_errors(&typed.diagnostics), "{:?}", typed.diagnostics);
        assert_eq!(typed.ty, None);
    })
    .unwrap();
}

/// 入力を待つ間に立った割り込みは、`:type` の始めに下ろす (docs/spec/repl.md の「割り込み」)。
#[test]
fn type_of_clears_a_stale_interrupt() {
    eml_cli::on_the_run_thread(|| {
        let control = Arc::new(Control::new(Limits::default()));
        let config = RunConfig::new(Clock::virtual_time()).with_control(Arc::clone(&control));
        let console = Console::new(&config);
        control.interrupt();
        assert_eq!(console.repl.type_of("1 + 1").ty.as_deref(), Some("Int"));
        assert_eq!(control.stop_bits() & Control::INTERRUPT, 0);
    })
    .unwrap();
}

/// 関数の大きなリストも、予算の分の要素だけを書く (docs/spec/repl.md の「上限」)。
#[test]
fn a_long_list_of_functions_is_cut_by_the_budget() {
    eml_cli::on_the_run_thread(|| {
        let mut console =
            Console::new(&RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug));
        let fns = "fns : Int -> List (Int -> Int) -> <Panic> List (Int -> Int)\n\
                   fns n acc = if n == 0 then acc else fns (n - 1) ((fn x -> x) :: acc)";
        assert_eq!(console.eval(fns).0, Outcome::Accepted);
        let (outcome, output, _) = console.eval("fns 100000 []");
        assert_eq!(outcome, Outcome::Accepted);
        assert_eq!(output.matches("<fn>").count(), 299, "{output}");
        assert!(
            output.ends_with(", ... ] : List (Int -> Int)\n"),
            "{output}"
        );
        assert_eq!(console.repl.close().leaks, None);
    })
    .unwrap();
}

/// 表示関数が呼んだ利用者の `show` が止まらなくても、確保量の上限で止まり、セッションは続く。表示器は入力と同じ実行の
/// 中の普通のコードなので、回復も割り込みも同じ安全点で働く (docs/spec/repl.md の「割り込みと実行時エラー」)。
#[test]
fn a_display_stopped_by_the_memory_limit_leaves_the_session_usable() {
    eml_cli::on_the_run_thread(|| {
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let control = Arc::new(Control::new(Limits {
                max_bytes: 1 << 22,
                ..Limits::default()
            }));
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_control(control);
            let mut console = Console::new(&config);
            for input in [
                "data Grow = | Grow",
                "grow : String -> String\ngrow s = grow (s ++ s)",
                "instance Show Grow where\n  show _ = grow \"x\"",
            ] {
                let (outcome, _, codes) = console.eval(input);
                assert_eq!(outcome, Outcome::Accepted, "{input}: {codes:?}");
            }
            let (outcome, output, _) = console.eval("(Grow, fn x -> x + 1)");
            let Outcome::Failed(error) = outcome else {
                panic!("expected the memory limit, got {outcome:?} (mode = {mode:?})");
            };
            assert!(
                error
                    .to_string()
                    .starts_with("the memory limit is exceeded"),
                "{error}"
            );
            assert_eq!(output, "");
            assert_eq!(console.eval("1 + 1").1, "2\n", "mode = {mode:?}");
            assert_eq!(console.repl.close().leaks, None, "mode = {mode:?}");
        }
    })
    .unwrap();
}

/// 書き込みを断る Host。
struct Unwritable;

impl Host for Unwritable {
    fn write_line(&self, _: Stream, _: &str) -> io::Result<()> {
        Err(io::Error::other("the pipe is closed"))
    }

    fn write(&self, _: Stream, _: &[u8]) -> io::Result<()> {
        Err(io::Error::other("the pipe is closed"))
    }

    fn flush(&self) -> io::Result<()> {
        Ok(())
    }

    fn open(&self, _: &str) -> io::Result<Opened> {
        Err(io::ErrorKind::NotFound.into())
    }
}

/// 結果を書けなければ、入力の式の先頭を指す出力の誤りになり、セッションは続く (docs/spec/repl.md の「割り込みと実行時
/// エラー」)。
#[test]
fn a_result_that_cannot_be_written_fails_at_the_input() {
    eml_cli::on_the_run_thread(|| {
        let mut repl = Repl::new(
            &RunConfig::new(Clock::virtual_time()),
            Packages::single(""),
            Box::new(MemorySource(&[])),
            HostRef::new(Arc::new(Unwritable)),
        );
        assert_eq!(repl.eval("let k = 2").outcome, Outcome::Accepted);
        let Outcome::Failed(error) = repl.eval("  k + 1").outcome else {
            panic!("expected an output error");
        };
        assert_eq!(
            error,
            RuntimeError::Fault {
                fault: RunFault::Extern(Fault::Output("the pipe is closed".into())),
                function: "<repl>".to_string(),
                at: Some(SourceLocation {
                    path: "<input 2>".to_string(),
                    line: 1,
                    column: 3,
                }),
                trace: None,
            }
        );
        assert_eq!(
            error.to_string(),
            "cannot write the output: the pipe is closed\n  at <input 2>:1:3"
        );
        assert_eq!(repl.eval("()").outcome, Outcome::Accepted);
    })
    .unwrap();
}

/// `()` と、フィールドのないコンストラクタとレコードも構造で書ける。`()` の表示関数は値を `unit` で受ける。
#[test]
fn units_and_fieldless_constructors_are_written() {
    eml_cli::on_the_run_thread(|| {
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let mut console = Console::new(&RunConfig::new(Clock::virtual_time()).with_mode(mode));
            assert_eq!(console.eval("[(), ()]").1, "[(), ()]\n");
            assert_eq!(
                console.eval("((), fn x -> x + 1)").1,
                "((), <fn>) : (Unit, Int -> <Panic> Int)\n"
            );
            assert_eq!(console.eval("data E = | E {} | F").0, Outcome::Accepted);
            assert_eq!(
                console.eval("(E {}, F, fn x -> x + 1)").1,
                "(E {}, F, <fn>) : (E, E, Int -> <Panic> Int)\n"
            );
            assert_eq!(console.repl.close().leaks, None, "mode = {mode:?}");
        }
    })
    .unwrap();
}

/// 表示関数が呼んだ利用者の `show` の実行時エラーは、入力の実行時エラーになり、セッションは続く
/// (docs/spec/repl.md の「結果の表示」)。`show` の row は空で `Panic` を起こせないので、型に出ない停止 (確保量の上限)
/// で止める。
#[test]
fn a_runtime_error_in_a_show_inside_a_display_fails_the_input() {
    eml_cli::on_the_run_thread(|| {
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let control = Arc::new(Control::new(Limits {
                max_bytes: 1 << 22,
                ..Limits::default()
            }));
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_control(control);
            let mut console = Console::new(&config);
            for input in [
                "data Bad = | Bad",
                "grow : String -> String\ngrow s = grow (s ++ s)",
                "instance Show Bad where\n  show _ = grow \"x\"",
            ] {
                let (outcome, _, codes) = console.eval(input);
                assert_eq!(outcome, Outcome::Accepted, "{input}: {codes:?}");
            }
            let (outcome, output, _) = console.eval("[(Bad, fn x -> x + 1)]");
            let Outcome::Failed(error) = outcome else {
                panic!("expected a runtime error, got {outcome:?}");
            };
            assert!(
                error
                    .to_string()
                    .starts_with("the memory limit is exceeded"),
                "{error}"
            );
            assert_eq!(output, "");
            assert_eq!(console.eval("1 + 1").1, "2\n");
            assert_eq!(console.repl.close().leaks, None, "mode = {mode:?}");
        }
    })
    .unwrap();
}

/// 10,000 文字ちょうどの結果は切らず、超えた結果は 10,000 文字に ` ...` を足す。型の ` : T` は切らない
/// (docs/spec/repl.md の「上限」)。
#[test]
fn a_result_is_cut_after_ten_thousand_chars() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        for input in [
            "rep : Int -> String -> <Panic> String\nrep n s = if n == 0 then s else rep (n - 1) (s ++ \"x\")",
            "data Big = | Big Int",
            "instance Show Big where\n  show (Big n) = match try_panic (fn () -> rep n \"\") with\n    | Ok s -> s\n    | Err message -> message",
        ] {
            let (outcome, _, codes) = console.eval(input);
            assert_eq!(outcome, Outcome::Accepted, "{input}: {codes:?}");
        }
        assert_eq!(
            console.eval("Big 10000").1,
            format!("{}\n", "x".repeat(10_000))
        );
        assert_eq!(
            console.eval("Big 10001").1,
            format!("{} ...\n", "x".repeat(10_000))
        );
        let typed = console.eval("(Big 9999, fn x -> x + 1)").1;
        // 切った所で開いたままの括弧は閉じているとみなす
        assert_eq!(
            typed,
            format!("({} ... : (Big, Int -> <Panic> Int)\n", "x".repeat(9_999))
        );
    })
    .unwrap();
}

/// `set_width` の幅で整形する。20 より狭い幅は 20 にする (docs/spec/repl.md の「結果の表示」)。
#[test]
fn set_width_formats_results_at_that_width() {
    eml_cli::on_the_run_thread(|| {
        let mut console = Console::new(&RunConfig::new(Clock::virtual_time()));
        let numbers = "[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]";
        assert_eq!(console.eval(numbers).1, format!("{numbers}\n"));
        console.repl.set_width(30);
        assert_eq!(
            console.eval(numbers).1,
            "[ 1, 2, 3, 4, 5, 6, 7, 8, 9\n, 10, 11, 12 ]\n"
        );
        console.repl.set_width(5);
        assert_eq!(
            console.eval(numbers).1,
            "[ 1, 2, 3, 4, 5, 6\n, 7, 8, 9, 10, 11\n, 12 ]\n"
        );
    })
    .unwrap();
}

/// 根の依存`m`だけを持ち、`m`のビットが`unsafe_ok`の表。
fn granted(unsafe_ok: bool) -> eml_hir::Packages {
    eml_hir::Packages::new(
        vec![
            eml_hir::Package {
                name: None,
                shown: String::new(),
                deps: vec![eml_hir::Dependency {
                    key: "m".to_string(),
                    package: PackageId::new(1),
                }],
                unsafe_ok: false,
            },
            eml_hir::Package {
                name: Some("cmath".to_string()),
                shown: "cmath/".to_string(),
                deps: Vec::new(),
                unsafe_ok,
            },
        ],
        Vec::new(),
    )
    .unwrap()
}

#[test]
fn unsafe_permission_lets_a_granted_dependency_call_c() {
    // 根が許しを与えた依存は、Cのライブラリを開いてCの関数を宣言でき、根のエントリがそれを呼べる
    const ABS: &str = "link on linux \"libm.so.6\"\nlink on macos \"m\"\nlink on windows \"ucrtbase\"\n\npub extern \"C\" pure fabs : Float -> Float\n";
    const ENTRY: &str = "import std.Float\nimport m.Abs\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (Float.truncate (Abs.fabs (0.0 - 3.0))))";
    let packages = granted(true);
    let files = [(PackageId::new(1), "Abs.em", ABS)];
    let (out, result) = eml_cli::on_the_run_thread(|| {
        eml_test_support::run(eml_test_support::with_packages(ENTRY, &packages, &files))
    })
    .unwrap();
    assert_eq!((out.as_str(), result), ("3\n", Ok(())));
}

#[test]
fn unsafe_permission_changes_no_type_or_core_ir() {
    // 層1のitemのない依存では、許しのあるなしで型とCore IRのダンプが同じである
    const VEC: &str = "pub data Vec =\n  | Vec Int\n\npub len : Vec -> Int\nlen (Vec n) = n\n";
    const ENTRY: &str = "import m.Base.Vec\n\nmain : Unit -> <IO> Unit\nmain () = println (show (Vec.len (Vec.Vec 3)))";
    let files = [(PackageId::new(1), "Base/Vec.em", VEC)];
    let dumps = |unsafe_ok: bool| {
        let packages = granted(unsafe_ok);
        let sources = eml_test_support::with_packages(ENTRY, &packages, &files);
        let checked = eml_test_support::check(sources);
        assert!(
            !has_errors(&checked.diagnostics),
            "{:?}",
            checked.diagnostics
        );
        let types = checked.user_types();
        // 名前はTranslateの直後に見る。後のパスが`len`を開くためである。比べるのは最後のLIRまでのすべてである
        let core = eml_core_ir::text::write(&eml_test_support::erase_core_origins(
            &eml_test_support::core_until(sources, eml_core_ir::Pass::Translate),
        ));
        let lir = eml_lir::text::write(&eml_test_support::erase_origins(&eml_test_support::lir(
            sources,
        )));
        (types, core, lir)
    };
    let (types, core, lir) = dumps(true);
    assert!(types.contains("cmath.Base.Vec"), "{types}");
    assert!(core.contains("cmath.Base.Vec.len"), "{core}");
    assert_eq!((types, core, lir), dumps(false));
}

#[test]
fn two_packages_with_the_same_module_path_keep_their_names() {
    // 根と依存`other`がどちらも`M`を持ち、`T`の構成子の形が違う。2つのモジュールの正式な名前は違い、構成子を値として
    // 渡す包みも2つある (docs/spec/modules.mdの「パッケージ」)
    const ROOT_M: &str = "pub data Ints =\n  | I Int Int\n  | NI\n\npub data Strs =\n  | P String String\n  | NP\n\npub data T =\n  | T Ints\n  | W Strs\n\npub mk : Unit -> Ints\nmk () = I 1 2\n\npub get : T -> String\nget (T _) = \"t\"\nget (W (P a _)) = a\nget (W NP) = \"np\"\n";
    const OTHER_M: &str = "pub data Bx =\n  | BX String\n  | NB\n\npub data T =\n  | X String\n  | T Bx\n\npub get : T -> String\nget (X s) = s\nget (T _) = \"bt\"\n";
    const ENTRY: &str = "import M as A\nimport k.M as B\n\ncall1 : Int -> (a -> b, a) -> <Panic> b\ncall1 n (f, x) = if n <= 0 then f x else call1 (n - 1) (f, x)\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  println (B.get (call1 3 (B.T, B.NB)))\n  println (A.get (call1 3 (A.T, A.mk ())))\n";
    let packages = eml_hir::Packages::new(
        vec![
            eml_hir::Package {
                name: None,
                shown: String::new(),
                deps: vec![eml_hir::Dependency {
                    key: "k".to_string(),
                    package: PackageId::new(1),
                }],
                unsafe_ok: false,
            },
            eml_hir::Package {
                name: Some("other".to_string()),
                shown: "other/".to_string(),
                deps: Vec::new(),
                unsafe_ok: false,
            },
        ],
        Vec::new(),
    )
    .unwrap();
    let files = [
        (PackageId::ROOT, "M.em", ROOT_M),
        (PackageId::new(1), "M.em", OTHER_M),
    ];
    let session = eml_test_support::with_packages(ENTRY, &packages, &files).session();
    let names: Vec<&str> = session
        .module_names()
        .filter(|name| name.ends_with('M'))
        .collect();
    assert_eq!(names, ["M", "other.M"]);
    let lir = eml_lir::text::write(&eml_test_support::erase_origins(&eml_test_support::lir(
        eml_test_support::with_packages(ENTRY, &packages, &files),
    )));
    assert!(lir.contains("$con$M.T"), "{lir}");
    assert!(lir.contains("$con$other.M.T"), "{lir}");
    let (out, result) = eml_cli::on_the_run_thread(|| {
        eml_test_support::run(eml_test_support::with_packages(ENTRY, &packages, &files))
    })
    .unwrap();
    assert_eq!((out.as_str(), result), ("bt\nt\n", Ok(())));
}
