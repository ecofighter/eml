//! テストのためにパイプラインを組む処理 (診断のないことを確かめるものを含む)、診断を文字列にする処理 (docs/implementation/testing.md)。
//!
//! この crate は、テストする crate の型をそのまま使う。そのため、使ってよいのは各 crate の `tests/` にある結合テスト
//! からだけである。`src/` の `#[cfg(test)]` から使うと、テストする crate が2つ別々にリンクされて型が合わなくなる。
//!
//! パイプラインは `eml_cli::Session` で組み、ここでは包むだけにする。CLI と同じ順で段階をつなぎ、同じ診断を集める
//! ため。段階は feature で選ぶ (`hir` < `types` < `core` < `run`)。各 crate は自分の段階までを有効にし、下流の crate に
//! テストを依存させない。

use std::fmt::Write;

#[cfg(feature = "hir")]
use eml_cli::Session;
use eml_diagnostics::{Diagnostic, FileId, Label, LineCol, SourceFiles, sort_diagnostics};
#[cfg(feature = "run")]
use std::sync::{LazyLock, Mutex, PoisonError};

#[cfg(feature = "run")]
mod fixtures;
#[cfg(feature = "run")]
pub use fixtures::{
    fixture_gate_open, fixture_gate_wait, fixture_spin_stop, fixture_spin_wait, fixture_symbols,
};
#[cfg(feature = "run")]
mod hosts;
#[cfg(feature = "run")]
pub use hosts::{Capture, CaptureHost, Written, capture_host, join_child_path};

#[cfg(feature = "run")]
use eml_clink::{Linked, Linker};
#[cfg(feature = "run")]
use eml_io::Clock;
#[cfg(feature = "run")]
use eml_runtime::image::{Census, Options};
#[cfg(feature = "run")]
use eml_sched::HostRef;
#[cfg(feature = "run")]
use eml_sched::config::{CompileMode, Finished, RunConfig, RunStats};
#[cfg(feature = "run")]
use eml_sched::error::RuntimeError;

pub struct Parsed {
    pub files: SourceFiles,
    pub file: FileId,
    pub parse: eml_syntax::Parse,
    pub diagnostics: Vec<Diagnostic>,
}

/// 段階の結果に、それを作った `Session` を添えたもの。`SourceFiles` は Clone できないので、ファイルは `Session` ごと
/// 持ち、メソッドで出す。段階の結果の欄は `Deref` で読む。
#[cfg(feature = "hir")]
pub struct WithSession<T> {
    session: Session,
    stage: T,
}

#[cfg(feature = "hir")]
impl<T> WithSession<T> {
    pub fn files(&self) -> &SourceFiles {
        self.session.files()
    }

    pub fn file(&self) -> FileId {
        self.session.entry().expect("a test program has an entry")
    }

    /// 段階の結果の欄を手放して使うテストのため。
    pub fn into_stage(self) -> T {
        self.stage
    }
}

#[cfg(feature = "hir")]
impl<T> std::ops::Deref for WithSession<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.stage
    }
}

/// `entry` をエントリにして IR を作る入力。`main` でない関数をエントリにするテストのため。
#[cfg(feature = "core")]
impl WithSession<eml_cli::Checked> {
    pub fn input(&self, entry: eml_hir::FunctionId) -> eml_core_ir::Input<'_> {
        eml_core_ir::Input {
            hir: &self.program,
            typed: &self.typed,
            entry,
            files: self.files(),
        }
    }
}

/// 利用者のモジュールの型のdump。`eml_types::dump`と同じ見出しつきの塊で、組み込みのモジュールを除く。どのテストの
/// 期待値にも標準ライブラリのすべての型が並ばないようにするため。
#[cfg(feature = "types")]
impl WithSession<eml_cli::Checked> {
    pub fn user_types(&self) -> String {
        let mut out = String::new();
        for (module, data) in self.program.modules.iter() {
            if self.program.origin(module).is_builtin() {
                continue;
            }
            out.push_str(&format!("-- {}\n", data.name));
            out.push_str(&eml_types::dump_module(
                &self.program,
                &self.typed,
                self.files(),
                module,
            ));
        }
        out
    }
}

/// HIR と、読み込み、構文、def_map、HIR の診断を、表示と同じ順 (`sort_diagnostics`) に並べたもの。
#[cfg(feature = "hir")]
pub type Lowered = WithSession<eml_cli::Lowered>;

/// HIR、型検査の結果と、読み込みから型までの診断を、表示と同じ順に並べたもの。
#[cfg(feature = "types")]
pub type Checked = WithSession<eml_cli::Checked>;

/// UI テスト以外のテストで登録する、エントリのファイルの表示のパス。
pub const ENTRY_PATH: &str = "test.em";

/// パイプラインに通すソースの集まり。エントリの本文だけ (`&str` から作る)、依存先のモジュールを足したもの (`with_modules`)、
/// いくつものパッケージを読むもの (`with_packages`)、標準ライブラリを差し替えたもの (`with_std`) がある。段階の関数は
/// どれもこれを受け取るので、ソースの組み方と止める段階を別々に選べる。
#[cfg(feature = "hir")]
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    /// 差し替えた`core`と`std`の木。
    builtins: Option<[&'a [(&'a str, &'a str)]; 2]>,
    entry: &'a str,
    modules: Modules<'a>,
}

#[cfg(feature = "hir")]
#[derive(Clone, Copy)]
enum Modules<'a> {
    /// 名無しの根1つのライブラリの (パス, 本文)。
    Root(&'a [(&'a str, &'a str)]),
    /// パッケージの表と、(パッケージ, パス, 本文)。
    Packages(
        &'a eml_hir::Packages,
        &'a [(eml_hir::PackageId, &'a str, &'a str)],
    ),
}

#[cfg(feature = "hir")]
impl<'a> From<&'a str> for Sources<'a> {
    fn from(entry: &'a str) -> Sources<'a> {
        with_modules(entry, &[])
    }
}

#[cfg(feature = "hir")]
impl<'a> From<&'a String> for Sources<'a> {
    fn from(entry: &'a String) -> Sources<'a> {
        with_modules(entry, &[])
    }
}

/// エントリの本文と、依存先のモジュール。`modules` は根からの相対パス (`"Report/Csv.em"`) と本文の組である。
#[cfg(feature = "hir")]
pub fn with_modules<'a>(entry: &'a str, modules: &'a [(&'a str, &'a str)]) -> Sources<'a> {
    Sources {
        builtins: None,
        entry,
        modules: Modules::Root(modules),
    }
}

/// エントリの本文と、`packages`のパッケージのモジュール。`files`は (パッケージ, ライブラリのディレクトリからのパス,
/// 本文) の組である。エントリは根のライブラリの`ENTRY_PATH`に置く。
#[cfg(feature = "hir")]
pub fn with_packages<'a>(
    entry: &'a str,
    packages: &'a eml_hir::Packages,
    files: &'a [(eml_hir::PackageId, &'a str, &'a str)],
) -> Sources<'a> {
    Sources {
        builtins: None,
        entry,
        modules: Modules::Packages(packages, files),
    }
}

/// 標準ライブラリの2つの木`core`と`std`を、それぞれ`(ファイル名, 本文)`の並びに差し替える。標準ライブラリの中のitemの
/// 扱いを確かめるテストのため。どちらの並びも`Prelude.em`を含める。externの索引が2つのPreludeの行を引くので、足りないと
/// panicする。
#[cfg(feature = "hir")]
pub fn with_std<'a>(
    core: &'a [(&'a str, &'a str)],
    std: &'a [(&'a str, &'a str)],
    entry: &'a str,
) -> Sources<'a> {
    Sources {
        builtins: Some([core, std]),
        entry,
        modules: Modules::Root(&[]),
    }
}

#[cfg(feature = "hir")]
impl Sources<'_> {
    pub fn session(self) -> Session {
        let file = eml_cli::Request::file(ENTRY_PATH, self.entry);
        match self.modules {
            Modules::Root(files) => self.load(&file, &eml_hir::MemorySource(files)),
            Modules::Packages(packages, files) => {
                let request = eml_cli::Request {
                    packages: std::borrow::Cow::Borrowed(packages),
                    ..file
                };
                self.load(&request, &eml_hir::MemoryPackages(files))
            }
        }
    }

    fn load(self, request: &eml_cli::Request, source: &dyn eml_cli::ModuleSource) -> Session {
        match self.builtins {
            // SAFETY: P5: テストが差し替える標準ライブラリは、表の型を宣言する
            Some([core, std]) => unsafe { Session::load_with_std(core, std, request, source) },
            None => Session::load(request, source),
        }
    }
}

pub fn source(text: &str) -> (SourceFiles, FileId) {
    let mut files = SourceFiles::new();
    let file = files.add(ENTRY_PATH, text);
    (files, file)
}

/// 構文の段だけを通す。どのテストでも lossless を確かめるため、木が元のテキストに戻ることもここで確認する。構文解析
/// するのは `SourceFiles` に保存したテキスト (先頭の BOM を除いたもの) である (docs/spec/lexical.md)。
pub fn parse(text: &str) -> Parsed {
    let (files, file) = source(text);
    let (parse, mut diagnostics) = eml_syntax::parse(file, files.text(file));
    assert_eq!(
        parse.syntax().text().to_string(),
        files.text(file),
        "tree must be lossless"
    );
    sort_diagnostics(&mut diagnostics);
    Parsed {
        files,
        file,
        parse,
        diagnostics,
    }
}

/// 診断には読み込みの段のものも入る。
#[cfg(feature = "hir")]
pub fn lower<'a>(sources: impl Into<Sources<'a>>) -> Lowered {
    let session = sources.into().session();
    let stage = session.lower();
    WithSession { session, stage }
}

/// 埋め込んだ標準ライブラリの `name` (`"String.em"` など) の組。差し替えた木に本物のモジュールを足すのに使う。
#[cfg(feature = "hir")]
pub fn std_module(name: &str) -> (&'static str, &'static str) {
    *eml_hir::STD
        .iter()
        .find(|(path, _)| *path == name)
        .expect("an embedded std module")
}

/// 診断は、読み込みの段と def_map の段のものである。
#[cfg(feature = "hir")]
pub fn def_map<'a>(sources: impl Into<Sources<'a>>) -> (eml_hir::DefMap, Vec<String>) {
    let session = sources.into().session();
    let eml_cli::DefMapped {
        def_map,
        diagnostics,
    } = session.def_map();
    (def_map, short(session.files(), &diagnostics))
}

/// 前提として診断のないソースを使うテストのため。条件を緩めないよう、警告も1件として数える。
pub fn parse_clean(text: &str) -> Parsed {
    let parsed = parse(text);
    assert_clean(&parsed.files, &parsed.diagnostics);
    parsed
}

#[cfg(feature = "hir")]
pub fn lower_clean(text: &str) -> Lowered {
    let lowered = lower(text);
    assert_clean(lowered.files(), &lowered.diagnostics);
    lowered
}

fn assert_clean(files: &SourceFiles, diagnostics: &[Diagnostic]) {
    assert!(
        diagnostics.is_empty(),
        "unexpected diagnostics:\n{}",
        short_text(files, diagnostics)
    );
}

#[cfg(feature = "types")]
pub fn check<'a>(sources: impl Into<Sources<'a>>) -> Checked {
    checked_session(sources.into().session())
}

/// REPL のセッションの入力を読み、型検査までを通す。入力の関数をエントリにした Core IR を見るテストのため。
#[cfg(feature = "types")]
pub fn check_inputs(inputs: &[eml_hir::SessionInput]) -> Checked {
    let session = Session::load_session(
        &eml_hir::Packages::single(""),
        inputs,
        eml_hir::EntryPlace::default(),
        &eml_hir::MemorySource(&[]),
    );
    checked_session(session)
}

/// REPLのセッションの入力を入力1, 2, …として`check_inputs`で検査し、最後の入力をエントリにしたLIRを作る。入力を
/// 実行系で流すテストのため。誤りのある入力ではpanicする。
#[cfg(feature = "core")]
pub fn lir_inputs(texts: &[&str]) -> eml_lir::Trusted {
    let inputs: Vec<eml_hir::SessionInput> = texts
        .iter()
        .zip(1..)
        .map(|(&text, number)| eml_hir::SessionInput {
            number,
            text,
            form: eml_hir::InputForm::Typed,
        })
        .collect();
    let checked = check_inputs(&inputs);
    let errors: Vec<String> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| format!("{} {}", d.code, d.message))
        .collect();
    assert!(errors.is_empty(), "the session has errors: {errors:?}");
    let entry = checked
        .program
        .input()
        .expect("the last input is an input function");
    let program = eml_core_ir::lower(checked.input(entry));
    // SAFETY: 誤りのないことを確かめた入力を、このパイプラインが検査して下ろしたLIRである (`eml_cli`の`lower_trusted`と
    // 同じ前提)
    unsafe { eml_lir::Trusted::new(program) }.unwrap_or_else(|error| panic!("{error}"))
}

#[cfg(feature = "types")]
fn checked_session(session: Session) -> Checked {
    let stage = session.check();
    WithSession { session, stage }
}

#[cfg(feature = "core")]
pub fn lir<'a>(sources: impl Into<Sources<'a>>) -> eml_lir::Trusted {
    compiled(sources.into().session().compile()).unwrap_or_else(|error| panic!("{error}"))
}

/// 確かめたいパスの直後の LIR を見るテストのため (docs/implementation/testing.md)。
#[cfg(feature = "core")]
pub fn lir_until<'a>(sources: impl Into<Sources<'a>>, last: eml_lir::Pass) -> eml_lir::Program {
    compiled(
        sources
            .into()
            .session()
            .compile_with(|input| eml_core_ir::lower_until(input, last)),
    )
}

/// 確かめたいパスの直後の Core IR を見るテストのため (docs/implementation/testing.md)。
#[cfg(feature = "core")]
pub fn core_until<'a>(
    sources: impl Into<Sources<'a>>,
    last: eml_core_ir::Pass,
) -> eml_core_ir::Program {
    compiled(
        sources
            .into()
            .session()
            .compile_with(|input| eml_core_ir::core_until(input, last)),
    )
}

/// 出どころを消したLIR。テキストの書き手は出どころをいつも書くので、出どころを見ないテストはこれを書く
/// (docs/implementation/testing.mdの「LIR のテキストの形」)。文と終端の出どころを`At::NONE`にし、スコープの表を
/// 既定の表にする。どちらも書き手が何も書かない形である。
#[cfg(feature = "core")]
pub fn erase_origins(program: &eml_lir::Program) -> eml_lir::Program {
    let mut program = program.clone();
    for function in &mut program.functions {
        for block in &mut function.blocks {
            for stmt in &mut block.stmts {
                stmt.at = eml_lir::At::NONE;
            }
            block.term.at = eml_lir::At::NONE;
        }
        function.scopes = vec![default_scope(&mut program.sources, &function.name)];
    }
    program
}

/// `erase_origins`のCore IRの版。
#[cfg(feature = "core")]
pub fn erase_core_origins(program: &eml_core_ir::Program) -> eml_core_ir::Program {
    let mut program = program.clone();
    for function in &mut program.functions {
        for block in &mut function.blocks {
            for stmt in &mut block.stmts {
                stmt.at = eml_lir::At::NONE;
            }
            block.term.at = eml_lir::At::NONE;
        }
        function.scopes = vec![default_scope(&mut program.sources, &function.name)];
    }
    program
}

/// 関数の名前の`Generated`のソースだけを持つ既定の表の根(docs/spec/lir.mdの「出どころ」)。
#[cfg(feature = "core")]
fn default_scope(sources: &mut Vec<eml_lir::Source>, name: &str) -> eml_lir::Scope {
    let generated = eml_lir::Source::generated(name);
    let index = match sources.iter().position(|source| *source == generated) {
        Some(index) => index,
        None => {
            sources.push(generated);
            sources.len() - 1
        }
    };
    eml_lir::Scope {
        source: eml_lir::SourceId(index as u32),
        parent: None,
    }
}

/// `eml run` と同じく、エラーがあれば IR を作らない。`main` がないこともエラーである。
#[cfg(feature = "core")]
fn compiled<P>(compiled: eml_cli::Compiled<P>) -> P {
    compiled
        .program
        .unwrap_or_else(|| panic!("{:#?}", compiled.diagnostics))
}

/// 実行のテストは、つねに検査モードで流す (docs/implementation/testing.md)。
#[cfg(feature = "run")]
pub fn run<'a>(sources: impl Into<Sources<'a>>) -> (String, Result<(), RuntimeError>) {
    let (out, result) = run_stats(sources);
    (out, result.map(|_| ()))
}

/// `RunStats` (仕事の回数と、ヒープの物体の数の最大) も返す。数を比べるテストのため。
#[cfg(feature = "run")]
pub fn run_stats<'a>(sources: impl Into<Sources<'a>>) -> (String, Result<RunStats, RuntimeError>) {
    run_stats_on(sources, capture())
}

/// `RunStats`のうち、スケジュールの方針で変わりうる欄を0にする。方針を変えた実行どうしは、残りの欄で比べる。
/// 0にする欄とその理由は次のとおりで、比べる欄がスケジュールによらない理由は
/// docs/implementation/testing.mdの「workerとseed」にある。
/// - `peak_objects`: 同時に生きている物体の数は、子の実行が交互に進む順で変わる
/// - `cancels`: 取り消しが届くと、届いた時点からそのタスクの仕事が変わる
#[cfg(feature = "run")]
pub fn schedule_independent(mut stats: RunStats) -> RunStats {
    stats.peak_objects = 0;
    stats.cancels = 0;
    stats
}

/// channelを使ったrunの`RunStats`のうち、スケジュールの方針によらない欄だけを残す。待つかどうかと、送り手が
/// 参照を持ち続けた品物の裏返しが順で変わり、仕事の回数がそれに従うので、残すのはタスクの数、時間の登録、捨てた失敗、
/// runの終わりに放したchannelの数、driverの完了の数だけである (docs/implementation/testing.mdの「workerとseed」)。
#[cfg(feature = "run")]
pub fn channel_independent(stats: RunStats) -> RunStats {
    RunStats {
        tasks: stats.tasks,
        timers: stats.timers,
        dropped_failures: stats.dropped_failures,
        channels_swept: stats.channels_swept,
        completions: stats.completions,
        ..RunStats::default()
    }
}

/// driverの操作を使ったrunの`RunStats`のうち、スケジュールの方針によらない欄だけを残す。操作が受け付けで終わって
/// 待ちを省くかが順で変わり、仕事の回数がそれに従うので、残すのはタスクの数、待ちの数、時間の登録、捨てた失敗、共有の
/// 印、runの終わりに放したchannelの数、driverの完了の数だけである (docs/implementation/testing.mdの「workerとseed」)。
#[cfg(feature = "run")]
pub fn driver_independent(stats: RunStats) -> RunStats {
    RunStats {
        tasks: stats.tasks,
        parks: stats.parks,
        timers: stats.timers,
        dropped_failures: stats.dropped_failures,
        shared_objects: stats.shared_objects,
        channels_swept: stats.channels_swept,
        completions: stats.completions,
        ..RunStats::default()
    }
}

/// `run_stats` と同じく流し、Host を呼び出し側が作る。スクリプトの引数 (`Env.args`) や標準入力を、大きさを変えて
/// 与えるテストのため。
#[cfg(feature = "run")]
pub fn run_stats_on<'a>(
    sources: impl Into<Sources<'a>>,
    host: CaptureHost,
) -> (String, Result<RunStats, RuntimeError>) {
    let program = lir(sources);
    let out = host.output();
    let result = execute(&program, &link(&program), &debug(), host.into_ref())
        .map(|finished| finished.stats);
    (out.contents(), result)
}

/// 上限のない新しい`Control`を持つ、debugモードの設定。止める理由のビットは`Control::clear`でしか下りないので、
/// 設定を使い回すと前の実行で立ったビットで次の実行が止まる。そのため実行ごとに作る。
#[cfg(feature = "run")]
fn debug() -> RunConfig {
    RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug)
}

/// 出力をメモリに捕まえ、相対パスをカレントディレクトリを基準にする Host。
#[cfg(feature = "run")]
pub fn capture() -> CaptureHost {
    CaptureHost::new(std::path::PathBuf::new())
}

/// 書いた行ごとに、書いたスレッドを覚えるHost。`panic_on`の行を書こうとするとpanicする。どのスレッドがプログラムの
/// コードを動かしたかを確かめるためにある。
#[cfg(feature = "run")]
pub struct RecordingHost {
    inner: CaptureHost,
    lines: Mutex<Vec<(String, std::thread::ThreadId)>>,
    panic_on: Option<&'static str>,
}

#[cfg(feature = "run")]
impl RecordingHost {
    /// Hostと、その標準出力の写し。
    pub fn new(panic_on: Option<&'static str>) -> (std::sync::Arc<RecordingHost>, Capture) {
        let inner = capture();
        let out = inner.output();
        let host = std::sync::Arc::new(RecordingHost {
            inner,
            lines: Default::default(),
            panic_on,
        });
        (host, out)
    }

    pub fn host_ref(self: &std::sync::Arc<RecordingHost>) -> HostRef {
        HostRef::new(std::sync::Arc::clone(self) as std::sync::Arc<dyn eml_heap::Host>)
    }

    /// 書いた行と、書いたスレッド。
    pub fn lines(&self) -> Vec<(String, std::thread::ThreadId)> {
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[cfg(feature = "run")]
impl eml_heap::Host for RecordingHost {
    fn write_line(&self, stream: eml_heap::Stream, line: &str) -> std::io::Result<()> {
        if self.panic_on == Some(line) {
            panic!("{line}");
        }
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((line.to_string(), std::thread::current().id()));
        self.inner.write_line(stream, line)
    }
    fn write(&self, stream: eml_heap::Stream, bytes: &[u8]) -> std::io::Result<()> {
        self.inner.write(stream, bytes)
    }
    fn flush(&self) -> std::io::Result<()> {
        self.inner.flush()
    }
    fn open(&self, path: &str) -> std::io::Result<eml_heap::Opened> {
        self.inner.open(path)
    }
}

/// テストのrunは、どれもこれを通る。runは`on_run_thread`のスレッドで、`options()`の`Options`で呼ぶ。
#[cfg(feature = "run")]
pub fn execute(
    program: &eml_lir::Trusted,
    linked: &Linked,
    config: &RunConfig,
    host: HostRef,
) -> Result<Finished, RuntimeError> {
    let config = sampled(config);
    on_run_thread(|| eml_jit::execute(program, linked, &config, host, options()))
}

/// テストのrunが使うsamplerの記録を置くディレクトリを指す環境変数。
#[cfg(feature = "run")]
const PROF_DIR: &str = "EML_TEST_PROF";

/// `PROF_DIR`があるとき、samplerのない設定にプロセス全体で1つの記録のsamplerを足して返す。スイートを1 kHzの
/// samplerの下で流し、中断された呼び出しの扱い (`EINTR`) をすべてのrunで試すためである。記録は終わらせない。
/// プロセスが終わっても、吸い出しの済んだところまでが読めるファイルが残る。設定にもうsamplerがあるrun
/// (`eml_jit/tests/prof.rs`)はそのままにする。変数があるのにプロファイル用のビルドでなければ、サンプルを取らない
/// まま通ってはならないのでpanicする (docs/implementation/testing.mdの「`eml_prof`の検証」)。
#[cfg(all(feature = "run", eml_prof))]
pub fn sampled(config: &RunConfig) -> RunConfig {
    use std::sync::OnceLock;
    static RECORDING: OnceLock<eml_prof::Recording> = OnceLock::new();

    let Some(dir) = std::env::var_os(PROF_DIR) else {
        return config.clone();
    };
    if config.prof.is_some() {
        return config.clone();
    }
    let recording = RECORDING.get_or_init(|| {
        let path = std::path::Path::new(&dir).join(format!("{}.prof", std::process::id()));
        let file = std::fs::File::create(&path)
            .unwrap_or_else(|error| panic!("{}: cannot create: {error}", path.display()));
        eml_prof::Recording::start(
            Box::new(file),
            eml_prof::MAX_HZ,
            &eml_sched::run::Phase::NAMES,
        )
        .unwrap_or_else(|reason| panic!("{PROF_DIR}: the recording is refused: {reason:?}"))
    });
    config.clone().with_prof(recording.sampler())
}

/// プロファイル用のビルドでないので、設定をそのまま返す。`PROF_DIR`があれば、サンプルを取らないまま通らないように
/// panicする。
#[cfg(all(feature = "run", not(eml_prof)))]
pub fn sampled(config: &RunConfig) -> RunConfig {
    assert!(
        std::env::var_os(PROF_DIR).is_none(),
        "{PROF_DIR} is set: sampling needs the profiling build (`--config .cargo/prof.toml`)"
    );
    config.clone()
}

/// `f`を`RUN_THREAD_STACK`のスタックを持つスレッドで呼び、その値を返す。`f`のpanicはそのまま呼ぶ側へ伝える。テストの
/// スレッドのスタックの大きさはテストの道具が決めるので、呼ぶスレッドを使うrunが頼れる大きさをここで1つに決める。
/// 分かれた席のメインのworkerは呼ぶスレッドで動くので、runを呼ぶテストは、`execute`を通るか、runを呼ぶ本体をここで
/// 動かす (docs/spec/native.mdの「メインのworker」)。
#[cfg(feature = "run")]
pub fn on_run_thread<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("eml-run-caller".to_string())
            .stack_size(RUN_THREAD_STACK)
            .spawn_scoped(scope, f)
            .expect("the thread of a run starts")
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    })
}

/// `execute`がrunを呼ぶスレッドのスタックのバイト数。
#[cfg(feature = "run")]
const RUN_THREAD_STACK: usize = 16 << 20;

/// テストのrunの`Options`を決める唯一の所。どのrunも終わりにcensusで漏れを確かめる。
#[cfg(feature = "run")]
pub fn options() -> Options {
    Options {
        census: Census::Check,
        ..Options::default()
    }
}

/// テストの binary の中で1つの linker を使い回し、ライブラリと橋渡しを作り直さずに済ませる。テストは並んで走るので
/// lock で守る。
#[cfg(feature = "run")]
static LINKER: LazyLock<Mutex<Linker>> = LazyLock::new(|| {
    // SAFETY: `fixture_symbols()`の関数はRustの`extern "C" fn`で、テストのプログラムはそれぞれの記号を同じ署名で
    // 宣言する。dtorの`fixture_handle_free`は`void f(void*)`で、どれもプロセスの間ずっとある
    Mutex::new(unsafe { Linker::new(Vec::new()).with_symbols(&fixture_symbols()) })
});

/// プログラムの C の関数をつなぎ、つなぐ失敗で panic する。C の関数のないプログラムは、lock も JIT も触らずに
/// `Linked::default()` を返す。
#[cfg(feature = "run")]
pub fn link(program: &eml_lir::Program) -> Linked {
    if program.c_functions.is_empty() && program.c_handles.is_empty() {
        return Linked::default();
    }
    // 別のテストがつなぐ途中で panic しても、`Linker` に壊れる不変条件はないので、毒を無視して使う
    LINKER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .link(&program.c_functions, &program.c_handles)
        .unwrap_or_else(|error| panic!("link error: {error}"))
}

/// 1件を `E0001 1:2 message` の1行にする。期待値を読みやすくするため、位置はバイトではなく行と列にする。
pub fn short(files: &SourceFiles, diagnostics: &[Diagnostic]) -> Vec<String> {
    diagnostics
        .iter()
        .map(|d| format!("{} {} {}", d.code, position(files, &d.primary), d.message))
        .collect()
}

/// `full` と同じく文字列にして、段階の表示の後ろにそのまま足せるようにする。
pub fn short_text(files: &SourceFiles, diagnostics: &[Diagnostic]) -> String {
    short(files, diagnostics)
        .into_iter()
        .map(|line| line + "\n")
        .collect()
}

/// 診断の形式は段階のテストごとに違うので、区切り方だけをここでそろえる。
pub fn with_diagnostics(mut dump: String, diagnostics: &str) -> String {
    if !diagnostics.is_empty() {
        dump.push_str("---\n");
        dump.push_str(diagnostics);
    }
    dump
}

/// fix のある診断ごとに、先頭の行に続けて編集を `開始..終了 "置き換える文字列"` の形で並べる。fix のない診断は出さない。
pub fn fixes(files: &SourceFiles, diagnostics: &[Diagnostic]) -> String {
    let mut out = String::new();
    for d in diagnostics {
        let Some(fix) = &d.fix else { continue };
        writeln!(
            out,
            "{} {} {}",
            d.code,
            position(files, &d.primary),
            fix.title
        )
        .unwrap();
        for edit in &fix.edits {
            let start = files.line_col(edit.file, edit.range.start());
            let end = files.line_col(edit.file, edit.range.end());
            writeln!(out, "  {start}..{end} {:?}", edit.replacement).unwrap();
        }
    }
    out
}

/// 1件を、先頭の行に続けてラベル、note、help を字下げした行にする。
pub fn full(files: &SourceFiles, diagnostics: &[Diagnostic]) -> String {
    report(diagnostics, |label| position(files, label).to_string())
}

/// 位置の前にファイルの表示のパスを付けた `full`。複数のモジュールのテストで、診断がどのファイルを指すかを読み分けるため。
pub fn full_with_paths(files: &SourceFiles, diagnostics: &[Diagnostic]) -> String {
    report(diagnostics, |label| located(files, label))
}

/// `test.em 1:2` の形の位置。
pub fn located(files: &SourceFiles, label: &Label) -> String {
    format!("{} {}", files.path(label.file), position(files, label))
}

fn report(diagnostics: &[Diagnostic], at: impl Fn(&Label) -> String) -> String {
    let mut out = String::new();
    for d in diagnostics {
        let primary = at(&d.primary);
        writeln!(out, "{} {primary} {}", d.code, d.message).unwrap();
        writeln!(out, "  {primary} {}", d.primary.message).unwrap();
        for label in &d.secondary {
            writeln!(out, "  {} {}", at(label), label.message).unwrap();
        }
        for note in &d.notes {
            writeln!(out, "  note: {note}").unwrap();
        }
        for help in &d.help {
            writeln!(out, "  help: {help}").unwrap();
        }
    }
    out
}

fn position(files: &SourceFiles, label: &Label) -> LineCol {
    files.line_col(label.file, label.range.start())
}
