use eml_cli::{
    FsProvider, MemorySource, ModulePath, ModuleSource, Options, ReadError, RunConfig, Session,
    execute,
};
use eml_diagnostics::{Diagnostic, has_errors};
use eml_test_support::capture_host;

use crate::common::temp_project;

/// import のないエントリだけのセッション。
fn single(text: &str) -> Session {
    Session::load("a.em", text, &MemorySource(&[]))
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
    let session = Session::load("a.em", text, &source);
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
            &[("Prelude.em", &prelude), eml_hir::STD[1]],
            "a.em",
            "f : Int\nf = extra",
            &MemorySource(&[]),
        )
    };
    assert!(session.check().diagnostics.is_empty());
}

/// 使われない `"unused"` を持ち、`s` を2回使うプログラム。
const TWICE: &str = "twice : String -> String\ntwice s =\n  let _ = \"unused\"\n  s ++ s\n\nmain : Unit -> <IO> Unit\nmain () = println (twice \"x\")";

#[test]
fn compile_with_core_until_stops_after_the_named_pass() {
    // translate の直後の Core IR には、contract が消す前の `"unused"` が残る
    let session = single(TWICE);
    let shown = |last| {
        let compiled = session.compile_with(|input| eml_core_ir::core_until(input, last));
        eml_core_ir::pretty(&compiled.program.unwrap())
    };
    assert!(shown(eml_core_ir::Pass::Translate).contains("\"unused\""));
}

#[test]
fn compile_with_lower_until_stops_after_the_named_pass() {
    // contract が使われない `"unused"` を消す。`s` を2回使うので、Perceus の後にだけ `dup` が入る
    let session = single(TWICE);
    let shown = |last| {
        let compiled = session.compile_with(|input| eml_core_ir::lower_until(input, last));
        eml_lir::pretty(&compiled.program.unwrap())
    };
    assert!(!shown(eml_lir::Pass::Contract).contains("\"unused\""));
    assert!(!shown(eml_lir::Pass::Contract).contains("dup"));
    assert!(shown(eml_lir::Pass::Perceus).contains("dup"));
    assert_eq!(
        shown(eml_lir::Pass::Perceus),
        eml_lir::pretty(&session.compile().program.unwrap())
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
        .unwrap();
    let (host, _) = capture_host(std::path::PathBuf::new());
    assert_eq!(
        execute(
            &program,
            &eml_cli::Linked::default(),
            &RunConfig::default(),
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
    assert_eq!(session.files().path(prelude), eml_hir::PRELUDE_PATH);
    assert_eq!(session.files().text(prelude), eml_hir::PRELUDE_SOURCE);
    // Prelude の範囲を指す診断を表示しても panic しない
    let label =
        eml_diagnostics::Label::new(prelude, eml_diagnostics::TextRange::empty(0.into()), "here");
    let diagnostic =
        eml_diagnostics::Diagnostic::error(eml_diagnostics::NOT_YET_SUPPORTED, "test", label);
    let rendered = eml_diagnostics::render(&[diagnostic], session.files());
    assert!(rendered.contains("<std>/Prelude.em"));
}

#[test]
fn the_prelude_alone_has_no_diagnostics() {
    assert!(single("").check().diagnostics.is_empty());
}

#[test]
fn user_module_names_leave_out_the_standard_library() {
    let source = MemorySource(&[("Util.em", "")]);
    let session = Session::load("main.em", "import Util\n", &source);
    assert_eq!(session.module_names().next(), Some("Prelude"));
    assert_eq!(
        session.user_module_names().collect::<Vec<_>>(),
        ["Main", "Util"]
    );
}

#[test]
fn a_session_registers_a_dependency_under_the_entry_directory() {
    let source = MemorySource(&[("Report/Csv.em", "x : Int\nx = y")]);
    let session = Session::load("app/main.em", "import Report.Csv\n", &source);
    let diagnostics = session.check().diagnostics;
    assert_eq!(codes(&diagnostics), ["E1001"]);
    assert_eq!(
        session.files().path(diagnostics[0].primary.file),
        "app/Report/Csv.em"
    );
    assert_eq!(session.files().path(session.entry()), "app/main.em");
}

#[test]
fn a_missing_main_points_at_the_entry() {
    let source = MemorySource(&[("Util.em", "pub x : Int\nx = 1")]);
    let session = Session::load("app/main.em", "import Util\n", &source);
    let compiled = session.compile();
    assert_eq!(codes(&compiled.diagnostics), ["E2003"]);
    assert_eq!(compiled.diagnostics[0].primary.file, session.entry());
}

#[test]
fn an_imported_main_does_not_start_the_program() {
    // `main` はエントリのモジュールからだけ探すので、import した `main` があっても E2003 にする (docs/spec/types.md)
    let source = MemorySource(&[("Util.em", "pub main : Unit -> <IO> Unit\nmain () = ()")]);
    let session = Session::load("main.em", "import Util (main)\n", &source);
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
    let read = FsProvider::new(&dir).read(&module_path(&["Report", "Csv"]));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(read, Ok("pub x : Int\nx = 1\n".to_string()));
}

#[test]
fn fs_provider_matches_the_case_of_every_segment() {
    let dir = temp_project("fs-case", &[("report/Csv.em", ""), ("Util/csv.em", "")]);
    let provider = FsProvider::new(&dir);
    let directory = provider.read(&module_path(&["Report", "Csv"]));
    let file = provider.read(&module_path(&["Util", "Csv"]));
    let missing = provider.read(&module_path(&["Util", "Json"]));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        directory,
        Err(ReadError::Unreadable(
            "the file is named `report`, and module paths match the case of file names exactly"
                .to_string()
        ))
    );
    assert_eq!(
        file,
        Err(ReadError::Unreadable(
            "the file is named `csv.em`, and module paths match the case of file names exactly"
                .to_string()
        ))
    );
    assert_eq!(missing, Err(ReadError::NotFound));
}

#[test]
fn a_module_in_a_differently_cased_directory_is_not_found() {
    let dir = temp_project("case", &[("report/Csv.em", "pub x : Int\nx = 1\n")]);
    let session = Session::load("main.em", "import Report.Csv\n", &FsProvider::new(&dir));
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
    let session = Session::load("main.em", "import Bad\n", &FsProvider::new(&dir));
    std::fs::remove_dir_all(&dir).unwrap();
    let diagnostics = session.check().diagnostics;
    assert_eq!(codes(&diagnostics), ["E1026"]);
    assert!(
        diagnostics[0]
            .message
            .contains("stream did not contain valid UTF-8"),
        "{}",
        diagnostics[0].message
    );
}

#[test]
fn a_directory_named_like_a_module_file_cannot_be_read() {
    let dir = temp_project("dir-module", &[("Csv.em/x.em", "")]);
    let session = Session::load("main.em", "import Csv\n", &FsProvider::new(&dir));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(codes(&session.check().diagnostics), ["E1026"]);
}

#[test]
fn files_that_are_not_imported_are_not_read() {
    // 根の下の .em をすべて読むのではなく、import をたどる (docs/spec/modules.md)
    let dir = temp_project("unrelated", &[("Broken.em", "€")]);
    let session = Session::load("main.em", "f : Int\nf = 1\n", &FsProvider::new(&dir));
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
    let program = single(TWICE).compile().program.unwrap();
    let (host, output) = capture_host(std::path::PathBuf::new());
    let config = RunConfig::default().with_debug_heap(true);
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

/// 深さの上限は 2^27 語である。確保量の上限は物理メモリの 80% で、物理メモリを読める macOS、Linux、Windows では有限である。
/// 既定の上限まで実際に再帰するテストは 1 GiB を使うので置かない。
#[test]
fn default_limits_bound_the_depth_and_the_memory() {
    let limits = eml_cli::default_limits();
    assert_eq!(limits.max_depth, 1 << 27);
    assert_eq!(limits.max_evv, usize::MAX);
    assert!(limits.max_bytes > 0);
    assert!(limits.max_bytes < usize::MAX);
}

/// `eml run`の既定のrunはworkerを1つだけ持つ。
#[test]
fn default_limits_run_one_worker() {
    assert_eq!(eml_cli::default_limits().workers, 1);
}
