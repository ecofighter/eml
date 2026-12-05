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
pub use fixtures::{eml_fixture_gate_open, eml_fixture_gate_wait, fixture_symbols};

#[cfg(feature = "run")]
pub use eml_cli::Engine;
#[cfg(feature = "run")]
use eml_clink::Linker;
#[cfg(feature = "run")]
use eml_nrt::image::{Census, Options};
#[cfg(feature = "run")]
use eml_sched::HostRef;
#[cfg(feature = "run")]
use eml_sched::config::{Finished, RunConfig, RunStats};
#[cfg(feature = "run")]
use eml_sched::error::RuntimeError;
#[cfg(feature = "run")]
use eml_vm::{CaptureHost, Linked};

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
        self.session.entry()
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

/// HIR と、読み込み、構文、def_map、HIR の診断を、表示と同じ順 (`sort_diagnostics`) に並べたもの。
#[cfg(feature = "hir")]
pub type Lowered = WithSession<eml_cli::Lowered>;

/// HIR、型検査の結果と、読み込みから型までの診断を、表示と同じ順に並べたもの。
#[cfg(feature = "types")]
pub type Checked = WithSession<eml_cli::Checked>;

/// UI テスト以外のテストで登録する、エントリのファイルの表示のパス。
pub const ENTRY_PATH: &str = "test.em";

/// パイプラインに通すソースの集まり。エントリの本文だけ (`&str` から作る)、依存先のモジュールを足したもの (`with_modules`)、
/// 標準ライブラリを差し替えたもの (`with_std`) の3つがある。段階の関数はどれもこれを受け取るので、ソースの組み方と
/// 止める段階を別々に選べる。
#[cfg(feature = "hir")]
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    std: Option<&'a [(&'a str, &'a str)]>,
    entry: &'a str,
    modules: &'a [(&'a str, &'a str)],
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
        std: None,
        entry,
        modules,
    }
}

/// 標準ライブラリを `(ファイル名, 本文)` の並びに差し替える。標準ライブラリの中の item の扱いを確かめるテストのため。
/// 並びは `Prelude.em` と、本物の `Fs.em` (または同じ extern の宣言を持つもの) を含める。extern の索引が両方を引くので、
/// 足りないと panic する。
#[cfg(feature = "hir")]
pub fn with_std<'a>(std: &'a [(&'a str, &'a str)], entry: &'a str) -> Sources<'a> {
    Sources {
        std: Some(std),
        entry,
        modules: &[],
    }
}

#[cfg(feature = "hir")]
impl Sources<'_> {
    pub fn session(self) -> Session {
        let source = eml_hir::MemorySource(self.modules);
        match self.std {
            // SAFETY: P5: テストが差し替える標準ライブラリは、表の型を宣言する
            Some(std) => unsafe { Session::load_with_std(std, ENTRY_PATH, self.entry, &source) },
            None => Session::load(ENTRY_PATH, self.entry, &source),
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
    let (session, _) = Session::load_session(
        inputs,
        None,
        &eml_hir::MemorySource(&[]),
        &eml_hir::ImportCache::default(),
    );
    checked_session(session)
}

#[cfg(feature = "types")]
fn checked_session(session: Session) -> Checked {
    let stage = session.check();
    WithSession { session, stage }
}

#[cfg(feature = "core")]
pub fn lir<'a>(sources: impl Into<Sources<'a>>) -> eml_lir::Trusted {
    compiled(sources.into().session().compile())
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

/// `RunStats` (仕事の回数と、ヒープの物体とスタックの語の数の最大) も返す。数を比べるテスト (`eml_vm` の
/// `scaling.rs` と `bench.rs`) のため。
#[cfg(feature = "run")]
pub fn run_stats<'a>(sources: impl Into<Sources<'a>>) -> (String, Result<RunStats, RuntimeError>) {
    run_stats_on(sources, capture())
}

/// `RunStats` のうち、スケジュールの方針で変わりうる欄を 0 にする。方針を変えた実行どうしは、残りの欄で比べる。
/// 0 にする欄とその理由は次のとおりで、比べる欄がスケジュールによらない理由は
/// docs/implementation/testing.md の「seed で流す」にある。
/// - `peak_objects`: 同時に生きている物体の数は、子の実行が交互に進む順で変わる
/// - `cancels`: 取り消しが届くと、届いた時点からそのタスクの仕事が変わる
#[cfg(feature = "run")]
pub fn schedule_independent(mut stats: RunStats) -> RunStats {
    stats.peak_objects = 0;
    stats.cancels = 0;
    stats
}

/// `schedule_independent`と同じく0にし、`shared_objects`と`reuses`も0にする。2つ以上のworkerでforkするネイティブの
/// runのためにある。ほかのworkerが取った`par`の右の子の終わりには共有の印が付き、親のフレームの中で動いた子には付かず、
/// どちらになるかはスケジュールで決まるので、この2つの数もそれに従う (docs/spec/native.mdの「VMとの違い」の2、
/// docs/implementation/testing.mdの「seedで流す」)。
#[cfg(feature = "run")]
pub fn shared_marks_independent(mut stats: RunStats) -> RunStats {
    stats.shared_objects = 0;
    stats.reuses = 0;
    schedule_independent(stats)
}

/// `RunStats`のうち、実行系で変わる欄を0にし、ほかの欄はみな残す。2つの実行系の検査モードのrunは、残りの欄で比べる。
/// 0にする欄とその理由は次のとおりである (docs/implementation/testing.mdの「ネイティブで流す」)。
/// - `peak_stack`: VMは自分のスタックの語を数え、ネイティブのコードにはその数がなく0を報告する
///   (docs/spec/native.mdの「実行の始めと終わり」)
/// - `par`を持つプログラムのrunの`peak_objects`: 1つのworkerでも、VMは右の子を準備のできた列に積んで後で動かし、
///   ネイティブのコードは左の子のすぐ後に親のフレームの中で動かすので、同時に生きている物体の数が変わる。`forks`は、
///   流したプログラムのLIRが`par`を持つか (`eml_lir::Program::forks`) である
#[cfg(feature = "run")]
pub fn engine_independent(mut stats: RunStats, forks: bool) -> RunStats {
    stats.peak_stack = 0;
    if forks {
        stats.peak_objects = 0;
    }
    stats
}

/// channel を使った run の `RunStats` のうち、スケジュールの方針によらない欄だけを残す。待つかどうかと、送り手が
/// 参照を持ち続けた品物の裏返しが順で変わり、仕事の回数がそれに従うので、残すのはタスクの数、時間の登録、捨てた失敗、
/// run の終わりに放した channel の数、driver の完了の数だけである (docs/implementation/testing.md の「seed で流す」)。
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

/// driver の操作を使った run の `RunStats` のうち、スケジュールの方針によらない欄だけを残す。操作が受け付けで終わって
/// 待ちを省くかが順で変わり、仕事の回数がそれに従うので、残すのはタスクの数、待ちの数、時間の登録、捨てた失敗、共有の
/// 印、run の終わりに放した channel の数、driver の完了の数だけである (docs/implementation/testing.md の「seed で流す」)。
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
    execute_on(&lir(sources), &checked(), host, Engine::Vm)
}

/// 上限のない新しい `Control` を持つ、検査モードの設定。止める理由のビットは `Control::clear` でしか下りないので、
/// 設定を使い回すと前の実行で立ったビットで次の実行が止まる。そのため実行ごとに作る。
#[cfg(feature = "run")]
fn checked() -> RunConfig {
    RunConfig::default().with_debug_heap(true)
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
    pub fn new(panic_on: Option<&'static str>) -> (std::sync::Arc<RecordingHost>, eml_vm::Capture) {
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
        HostRef::new(std::sync::Arc::clone(self) as std::sync::Arc<dyn eml_rt::Host>)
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
impl eml_rt::Host for RecordingHost {
    fn write_line(&self, stream: eml_rt::Stream, line: &str) -> std::io::Result<()> {
        if self.panic_on == Some(line) {
            panic!("{line}");
        }
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((line.to_string(), std::thread::current().id()));
        self.inner.write_line(stream, line)
    }
    fn write(&self, stream: eml_rt::Stream, bytes: &[u8]) -> std::io::Result<()> {
        self.inner.write(stream, bytes)
    }
    fn flush(&self) -> std::io::Result<()> {
        self.inner.flush()
    }
    fn open(&self, path: &str) -> std::io::Result<eml_rt::Opened> {
        self.inner.open(path)
    }
}

/// LIR を `capture()` の Host で実行する。上限の値に頼るテストは、`RunConfig` を自分で作って渡す。
#[cfg(feature = "run")]
pub fn execute(
    program: &eml_lir::Trusted,
    config: &RunConfig,
) -> (String, Result<RunStats, RuntimeError>) {
    execute_on(program, config, capture(), Engine::Vm)
}

/// LIRを`engine`で`host`に実行し、捕まえた標準出力を返す。速いネイティブのコードは数えないので、その`RunStats`は
/// 既定の値になる。
#[cfg(feature = "run")]
pub fn execute_on(
    program: &eml_lir::Trusted,
    config: &RunConfig,
    host: CaptureHost,
    engine: Engine,
) -> (String, Result<RunStats, RuntimeError>) {
    let out = host.output();
    let result =
        execute_finished(program, config, host.into_ref(), engine).map(|finished| finished.stats);
    (out.contents(), result)
}

/// `execute_on` と同じく流し、`Finished` のまま返す。終了コードを両方の実行系で比べるテストのため。
#[cfg(feature = "run")]
pub fn execute_finished(
    program: &eml_lir::Trusted,
    config: &RunConfig,
    host: HostRef,
    engine: Engine,
) -> Result<Finished, RuntimeError> {
    let linked = link(program);
    match engine {
        Engine::Vm => eml_cli::execute_on(engine, program, &linked, config, host),
        Engine::Native => execute_native(program, &linked, config, host),
    }
}

/// ネイティブのテストの実行は、どれもこれを通る。runは`on_native_caller`のスレッドで呼ぶ。
#[cfg(feature = "run")]
pub fn execute_native(
    program: &eml_lir::Trusted,
    linked: &Linked,
    config: &RunConfig,
    host: HostRef,
) -> Result<Finished, RuntimeError> {
    on_native_caller(|| eml_native::execute(program, linked, config, host, native_options()))
}

/// `f`を`NATIVE_CALLER_STACK`のスタックを持つスレッドで呼び、その値を返す。`f`のpanicはそのまま呼ぶ側へ伝える。テストの
/// スレッドのスタックの大きさはテストの道具が決めるので、呼ぶスレッドを使うrunが頼れる大きさをここで1つに決める。
/// 分かれた席のメインのworkerは呼ぶスレッドで動くので、ネイティブのrunを呼ぶテストは、`execute_native`を通るか、
/// runを呼ぶ本体をここで動かす (docs/spec/native.mdの「メインのworker」)。
#[cfg(feature = "run")]
pub fn on_native_caller<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("eml-native-caller".to_string())
            .stack_size(NATIVE_CALLER_STACK)
            .spawn_scoped(scope, f)
            .expect("the thread of a native run starts")
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    })
}

/// `execute_native`がrunを呼ぶスレッドのスタックのバイト数。
#[cfg(feature = "run")]
const NATIVE_CALLER_STACK: usize = 16 << 20;

/// テストのネイティブのrunの`Options`を決める唯一の所。どのrunも終わりにcensusで漏れを確かめる。
#[cfg(feature = "run")]
pub fn native_options() -> Options {
    Options {
        census: Census::Check,
        ..Options::default()
    }
}

/// テストの binary の中で1つの linker を使い回し、ライブラリと橋渡しを作り直さずに済ませる。テストは並んで走るので
/// lock で守る。
#[cfg(feature = "run")]
static LINKER: LazyLock<Mutex<Linker>> = LazyLock::new(|| {
    // SAFETY: `fixture_symbols()` の関数は Rust の `extern "C" fn` で、テストのプログラムはそれぞれの記号を同じ署名で
    // 宣言する。dtor の `eml_fixture_handle_free` は `void f(void*)` で、どれもプロセスの間ずっとある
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
