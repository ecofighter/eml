//! UI テストからプロセス内で呼べるように、CLI の中身をバイナリではなく lib に置く。
//!
//! パイプラインを組むのは `Session` だけで、CLI も `eml_test_support` もこれを通す。CLI とテストが同じ順で段階をつなぎ、
//! 同じ診断を集めるためである。段階は feature (`types` < `core` < `run`) で選ぶ。`eml_test_support` がこの feature で
//! 段階を選ぶので、各 crate のテストは自分より下流の crate を組み立てない (docs/implementation/testing.md)。

// このcrateの`src/`で`unsafe`の操作を書くのは、`lower_trusted`、`Session::compile`、`FrontEnd::request`、`Repl::evaluate`、
// `Repl::run`と、binの`main.rs`の`FrontEnd::at`の呼び出しと`terminal.rs`の`stdout_width`だけである
// (docs/implementation/architecture.mdの「CLI と lib API」)。物理メモリを読む呼び出しは`eml_io`にある。
#[cfg(feature = "run")]
pub mod build;
#[cfg(feature = "core")]
pub mod front;
mod fs_provider;
pub mod lines;
pub mod package;
pub mod pretty;
#[cfg(feature = "run")]
pub mod prof;
#[cfg(feature = "run")]
mod repl;
#[cfg(feature = "core")]
mod scratch;
#[cfg(feature = "core")]
pub mod seam;

#[cfg(feature = "types")]
use eml_diagnostics::has_errors;
use eml_diagnostics::{Diagnostic, FileId, SourceFiles, sort_diagnostics};

#[cfg(feature = "run")]
pub use eml_clink::{LinkError, Linked, Linker};
pub use eml_hir::{
    Dependency, EntryPlace, MemoryPackages, MemorySource, ModulePath, ModuleSource, Package,
    PackageId, Packages, ReadError, Request, Target, Unreadable,
};
#[cfg(feature = "run")]
pub use eml_io::Clock;
#[cfg(feature = "run")]
pub use eml_io::Doorbell;
#[cfg(feature = "run")]
pub use eml_io::{Masked, script_host, stdio_host};
#[cfg(feature = "run")]
pub use eml_jit::{Options, execute};
#[cfg(feature = "gui")]
pub use eml_runtime::gui::{Backend, Script, park as gui_park};
#[cfg(feature = "run")]
pub use eml_runtime::process::default_limits;
#[cfg(feature = "run")]
pub use eml_sched::config::{CompileMode, Finished, RunConfig, RunStats, Sched};
#[cfg(feature = "run")]
pub use eml_sched::driver::{Signal, VirtualSignal};
#[cfg(feature = "run")]
pub use eml_sched::error::{RunFault, RuntimeError, SourceLocation};
#[cfg(feature = "gui")]
pub use eml_sched::park::ParkFactory;
#[cfg(feature = "run")]
pub use eml_sched::{Control, HostRef, Limits, Stop};
pub use eml_syntax::{InputStatus, input_status};
pub use fs_provider::FsProvider;
#[cfg(feature = "run")]
pub use repl::{Closed, Evaluated, Outcome, Repl, ReplFile, Typed};

/// `DefMap` と、読み込みの段と def_map の段の診断。
pub struct DefMapped {
    pub def_map: eml_hir::DefMap,
    pub diagnostics: Vec<Diagnostic>,
}

pub struct Lowered {
    pub program: eml_hir::Program,
    pub diagnostics: Vec<Diagnostic>,
}

#[cfg(feature = "types")]
pub struct Checked {
    pub program: eml_hir::Program,
    pub typed: eml_types::TypedProgram,
    pub diagnostics: Vec<Diagnostic>,
}

/// 呼び出し側が実行の前に診断を表示できるように、検査と実行を別の関数にする (docs/implementation/architecture.md)。
#[cfg(feature = "core")]
#[derive(Debug)]
pub struct Compiled<P> {
    /// 警告を含む。
    pub diagnostics: Vec<Diagnostic>,
    /// エラーがあれば `None`。
    pub program: Option<P>,
}

/// 1回の検査や実行で読むソースの集まり。読み込みの段が Prelude、エントリ、import でたどった依存先を登録する
/// (docs/implementation/architecture.md の「CLI と lib API」)。`eml_cli` は段階をつなぐだけで、診断を自分では作らない。
///
/// 段階のメソッドは、エラーがあっても止めずに、読み込みの結果から呼ばれた段階までをすべて実行する。1回の実行で、
/// 独立した複数のエラーを報告するため。途中の結果は持たない。段階の結果の診断は、読み込みの段からその段階までの
/// すべての診断を、表示と同じ順 (`sort_diagnostics`) に並べたものである。
pub struct Session {
    loaded: eml_hir::Loaded,
    /// 構文解析、`ItemTree`、読み込みの段の診断。
    load_diagnostics: Vec<Diagnostic>,
}

impl Session {
    /// ファイルはここで読み終える。段階のメソッドはどれも同じ読み込みの結果を使う。
    pub fn load(request: &Request<'_>, source: &dyn ModuleSource) -> Session {
        Session::new(eml_hir::load(request, &*source.snapshot()))
    }

    /// 標準ライブラリの2つの木`core`と`std`を、それぞれ`(ファイル名, 本文)`の並びに差し替えて読む。標準ライブラリの
    /// 中のitemの扱いを確かめるテストのためのインターフェースである。並びの条件は`eml_hir::load_with_std`と同じである。
    ///
    /// # Safety
    ///
    /// P5: 差し替えた標準ライブラリのどの`extern`の宣言も、組み込みの表の行が前提にする型を持つ。標準ライブラリを
    /// 差し替えることは、信頼するコードを差し替えることである。externの行は標準ライブラリのシグネチャの型の値を
    /// 受け取り、差し替えた宣言を表と比べるものはない (docs/spec/lir.mdの「エンジンの約束」)。
    pub unsafe fn load_with_std(
        core: &[(&str, &str)],
        std: &[(&str, &str)],
        request: &Request<'_>,
        source: &dyn ModuleSource,
    ) -> Session {
        let source = &*source.snapshot();
        Session::new(eml_hir::load_with_std(core, std, request, source))
    }

    /// セッションの受け付けた入力と今の入力を、入力ごとのモジュールとして読む
    /// (docs/spec/modules.mdの「REPL のセッション」)。`place`は`:load`のファイルの置き場所である。前の入力が読んだ
    /// モジュールを固定するのは呼ぶ側で、`ImportCache::over`で固定を重ねたソースを渡す。
    ///
    /// # Panics
    ///
    /// 2つの入力が同じ番号を持つとき (`eml_hir::load_session`)。
    pub fn load_session(
        packages: &Packages,
        inputs: &[eml_hir::SessionInput],
        place: EntryPlace<'_>,
        source: &dyn ModuleSource,
    ) -> Session {
        Session::new(eml_hir::load_session(
            eml_hir::CORE,
            eml_hir::STD,
            packages,
            inputs,
            place,
            &*source.snapshot(),
        ))
    }

    fn new((loaded, load_diagnostics): (eml_hir::Loaded, Vec<Diagnostic>)) -> Session {
        Session {
            loaded,
            load_diagnostics,
        }
    }

    /// 診断の表示に使う。
    pub fn files(&self) -> &SourceFiles {
        &self.loaded.files
    }

    /// 診断を表示するファイルを、セッションを手放して返す。診断と一緒にファイルを持ち運ぶ呼び出し側のため。
    pub fn into_files(self) -> SourceFiles {
        self.loaded.files
    }

    /// `core.Prelude`の番号。Preludeの範囲を指す診断を確かめるのに使う。
    pub fn prelude(&self) -> FileId {
        self.loaded.prelude
    }

    /// エントリのファイルの番号。`main`がないことの診断はここを指す。ライブラリの検査では`None`である。
    pub fn entry(&self) -> Option<FileId> {
        self.loaded.entry
    }

    /// この読み込みがソースから読めたモジュールの鍵とテキスト。見つけた順に並ぶ。REPLはこれで`ImportCache`を広げる。
    pub fn read_modules(&self) -> impl Iterator<Item = (PackageId, &ModulePath, &str)> {
        self.loaded.read_modules()
    }

    /// この読み込みがソースに問い合わせたどの鍵も、答えの種類 (読めたら`Ok`) とともに問い合わせた順に返す
    /// (docs/spec/modules.mdの「モジュール」)。
    pub fn lookups(
        &self,
    ) -> impl Iterator<Item = (PackageId, &ModulePath, Result<(), &ReadError>)> {
        self.loaded.lookups.iter().map(|lookup| {
            (
                lookup.package,
                &lookup.path,
                lookup.answer.as_ref().copied(),
            )
        })
    }

    /// 読み込んだモジュールの名前。番号の順で、2つのPrelude、エントリ (`Main`) の後に、importを幅優先でたどって見つけた順の
    /// モジュールが並ぶ。ライブラリの検査にはエントリがなく、2からライブラリのモジュールがモジュールのパスの順に並び、その後に
    /// 見つけた順のモジュールが続く (`eml_hir::Loaded::modules`)。
    pub fn module_names(&self) -> impl Iterator<Item = &str> {
        self.loaded
            .modules
            .iter()
            .map(|module| module.name.as_str())
    }

    /// 出どころがパッケージのモジュールの名前。エントリ (`Main`) と、importでたどった依存先である。標準ライブラリはいつも
    /// 読み込むので、UI テストの harness は 1ファイルのテストが import していないことをこれで確かめる。
    pub fn user_module_names(&self) -> impl Iterator<Item = &str> {
        self.loaded
            .modules
            .iter()
            .filter(|module| matches!(module.origin, eml_hir::ModuleOrigin::Package(_)))
            .map(|module| module.name.as_str())
    }

    pub fn def_map(&self) -> DefMapped {
        let mut diagnostics = self.load_diagnostics.clone();
        let (def_map, stage) = eml_hir::def_map(&self.loaded);
        diagnostics.extend(stage);
        sort_diagnostics(&mut diagnostics);
        DefMapped {
            def_map,
            diagnostics,
        }
    }

    pub fn lower(&self) -> Lowered {
        let DefMapped {
            def_map,
            mut diagnostics,
        } = self.def_map();
        let (program, stage) = eml_hir::lower(&def_map, &self.loaded.modules);
        diagnostics.extend(stage);
        sort_diagnostics(&mut diagnostics);
        Lowered {
            program,
            diagnostics,
        }
    }

    #[cfg(feature = "types")]
    pub fn check(&self) -> Checked {
        let Lowered {
            program,
            mut diagnostics,
        } = self.lower();
        let (typed, stage) = eml_types::check(&program, self.files());
        diagnostics.extend(stage);
        assert!(
            typed.verified || eml_diagnostics::has_errors(&diagnostics),
            "a body is not verified, and no diagnostic says why"
        );
        sort_diagnostics(&mut diagnostics);
        // 誤りの型はどの型とも合うので、診断を出さずに作ると合わないプログラムを受理する
        // (docs/spec/types.mdの「エラーの扱い」)
        assert!(
            has_errors(&diagnostics) || !typed.has_error_types(),
            "an error type or an error node exists only beside a diagnostic"
        );
        Checked {
            program,
            typed,
            diagnostics,
        }
    }

    /// 推論の結果の型のdump(`eml debug types`)。誤りがあっても、読み込んだどのモジュールも書く
    /// (docs/implementation/testing.mdの「型のdump」)。
    #[cfg(feature = "types")]
    pub fn dump_types(&self) -> (String, Vec<Diagnostic>) {
        let Checked {
            program,
            typed,
            diagnostics,
        } = self.check();
        (eml_types::dump(&program, &typed, self.files()), diagnostics)
    }

    /// `pass`の直後のCore IRのテキスト(`eml debug core`)。誤りがあればテキストはなく、診断だけを返す。
    ///
    /// # Panics
    ///
    /// ライブラリの検査のセッションで呼ぶとpanicする(`compile_with`と同じ)。
    #[cfg(feature = "core")]
    pub fn dump_core(&self, pass: eml_core_ir::Pass) -> (Option<String>, Vec<Diagnostic>) {
        let compiled = self
            .compile_with(|input| eml_core_ir::text::write(&eml_core_ir::core_until(input, pass)));
        (compiled.program, compiled.diagnostics)
    }

    /// `pass`の直後のLIRのテキスト(`eml debug lir`)。パスの生の出力を書くが、書き手が番号と順を決めるので、
    /// `Reuse`の後のテキストはエンジンに渡す正規形のプログラムのテキストに等しい(docs/spec/lir.mdの「正規形」)。
    ///
    /// # Panics
    ///
    /// ライブラリの検査のセッションで呼ぶとpanicする(`compile_with`と同じ)。
    #[cfg(feature = "core")]
    pub fn dump_lir(&self, pass: eml_lir::Pass) -> (Option<String>, Vec<Diagnostic>) {
        let compiled =
            self.compile_with(|input| eml_lir::text::write(&eml_core_ir::lower_until(input, pass)));
        (compiled.program, compiled.diagnostics)
    }

    /// reuseの後のLIRを作る。LIRの上限を超えるプログラムは、その誤りを返す(docs/spec/lir.mdの「verifier」)。
    ///
    /// # Panics
    ///
    /// ライブラリの検査のセッションで呼ぶとpanicする(`compile_with`と同じ)。
    #[cfg(feature = "core")]
    pub fn compile(&self) -> Compiled<Result<eml_lir::Trusted, eml_lir::LimitError>> {
        // SAFETY: `compile_with`は、このセッションのプログラムで診断に誤りがないものにだけ`lower`を呼ぶ
        self.compile_with(|input| unsafe { lower_trusted(input) })
    }

    /// 検査が通れば、`lower`でIRを作る。パスの順番は`eml_core_ir`と`eml_lir`だけが知るので、IRを作る関数を
    /// 受け取る。テストは`eml_core_ir::lower_until`や`core_until`を渡して、確かめたいパスの直後で止める。
    ///
    /// # Panics
    ///
    /// ライブラリの検査のセッションで呼ぶとpanicする。CLIはライブラリを検査するだけでコンパイルしない。
    #[cfg(feature = "core")]
    pub fn compile_with<P>(&self, lower: impl FnOnce(eml_core_ir::Input) -> P) -> Compiled<P> {
        let entry = self.loaded.entry.expect("a library session has no entry");
        let Checked {
            program,
            typed,
            mut diagnostics,
        } = self.check();
        // `main` がないことは実行するときだけ誤りにする。`main` を持たないファイルも検査できるようにするため (docs/spec/types.md)
        let main = program.main();
        if main.is_none() {
            diagnostics.push(eml_types::missing_main(entry));
        }
        sort_diagnostics(&mut diagnostics);
        // Core IR は誤りのないプログラムだけを受け取る (docs/implementation/architecture.md)
        let program = match main {
            Some(entry) if !has_errors(&diagnostics) => Some(lower(eml_core_ir::Input {
                hir: &program,
                typed: &typed,
                entry,
                files: self.files(),
            })),
            _ => None,
        };
        Compiled {
            diagnostics,
            program,
        }
    }
}

/// 1つのファイルのCSTのdump(`eml debug cst`)と構文の診断。パイプラインを通さず、manifestもimportも見ない。
/// `shown`は診断に出すパスで、先頭のBOMは`SourceFiles`が除く(docs/implementation/testing.mdの「CSTのdump」)。
pub fn syntax_dump(shown: &str, text: &str) -> (String, Vec<Diagnostic>, SourceFiles) {
    let mut files = SourceFiles::new();
    let file = files.add(shown, text);
    let (parse, mut diagnostics) = eml_syntax::parse(file, files.text(file));
    sort_diagnostics(&mut diagnostics);
    (eml_syntax::debug_tree(&parse.syntax()), diagnostics, files)
}

/// このセッションのパイプラインからエンジンに渡すLIRを作る。`eml_cli`で`Trusted::new`を呼ぶのは、ここと
/// `FrontEnd::request`だけである。LIRの上限を超えるプログラムはソースから書けるので誤りを返し、ほかにverifierが拒む
/// プログラムはコンパイラの誤りなので、どのビルドでもpanicする。
///
/// # Safety
///
/// `input`は、このセッションが自分のパイプラインで検査した、誤りのないプログラムである。呼ぶ側は、診断に誤りがない
/// ことを確かめてから呼ぶ。
#[cfg(feature = "core")]
pub(crate) unsafe fn lower_trusted(
    input: eml_core_ir::Input,
) -> Result<eml_lir::Trusted, eml_lir::LimitError> {
    let program = eml_core_ir::lower(input);
    // SAFETY: 呼ぶ側がこの関数の約束を守り、LIRはコンパイラ自身のパイプラインが作る。verifierが確かめられない
    // 「実行の前提」はこのパイプラインが守る (docs/spec/lir.mdの「エンジンの約束」)。1つの名前が1つの定義を指す
    // ことは、`Packages::new`が確かめるパッケージの表の規則と、読み込みの段のどのビルドでも働くassertによる
    // (docs/spec/modules.mdの「パッケージ」)
    match unsafe { eml_lir::Trusted::new(program) } {
        Ok(trusted) => Ok(trusted),
        Err(eml_lir::Refusal::Limit(error)) => Err(error),
        Err(eml_lir::Refusal::Invalid(error)) => panic!("internal error: invalid LIR: {error}"),
    }
}

/// `eml repl`の上限。確保量は物理メモリの40%である。回復は写す間に古いヒープと写しを同時に持つので、合わせて
/// `eml run`と同じ80%に収める (docs/spec/repl.mdの「コマンドライン」)。
#[cfg(feature = "run")]
pub fn repl_limits() -> Limits {
    Limits {
        max_bytes: eml_io::physical_memory().map_or(usize::MAX, |bytes| bytes / 5 * 2),
        ..default_limits()
    }
}

/// `run`を`Options.stack`の大きさの始めたスレッドで動かし、終わるまで待つ。`eml repl`と`Repl`のテストが使う。`eml run`は
/// 使わず、最初のスレッドでrunを呼ぶ (docs/spec/native.mdの「メインのworker」)。最初のスレッドは待つだけなので、待つ間
/// SIGINTとSIGTERMを塞ぐ。始めたスレッドはrunを呼ぶスレッドである。合わせた席のrunでは、そのスレッドがworker 0なので
/// 塞がず、シグナルを受けるのはそのスレッドである (docs/spec/scheduler.mdの「runの手順」、docs/spec/native.mdの「セッション」)。
/// 始めたスレッドのpanicは、塞ぎを戻した後に最初のスレッドでもう一度起こし、runが最初のスレッドで動いたときと同じ
/// 終わり方にする。
#[cfg(feature = "run")]
pub fn on_the_run_thread<T: Send>(run: impl FnOnce() -> T + Send) -> std::io::Result<T> {
    eml_io::thread_scope(|threads| {
        // 始めたスレッドは、最初のスレッドが2つを塞ぐまで何も動かさない。始めたスレッドは合わせた席のworker 0なので、
        // 塞がずに始める。始める前に塞ぐと、新しいスレッドが塞ぎを受け継ぐ。動き出してから塞ぐと、runの間にシグナルが
        // 最初のスレッドへ行きうる
        let (open, gate) = std::sync::mpsc::channel::<()>();
        let stack = Options::default().stack;
        let thread = threads.spawn("eml-run".into(), Some(stack), false, move || {
            let _ = gate.recv();
            run()
        })?;
        let joined = {
            let _blocked = Masked::new();
            drop(open);
            thread.join()
        };
        Ok(joined.unwrap_or_else(|payload| std::panic::resume_unwind(payload)))
    })
}
