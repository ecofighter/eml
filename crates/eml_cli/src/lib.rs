//! UI テストからプロセス内で呼べるように、CLI の中身をバイナリではなく lib に置く。
//!
//! パイプラインを組むのは `Session` だけで、CLI も `eml_test_support` もこれを通す。CLI とテストが同じ順で段階をつなぎ、
//! 同じ診断を集めるためである。段階は feature (`types` < `core` < `run`) で選ぶ。`eml_test_support` がこの feature で
//! 段階を選ぶので、各 crate のテストは自分より下流の crate を組み立てない (docs/implementation/testing.md)。

mod fs_provider;
pub mod lines;
pub mod pretty;
#[cfg(feature = "run")]
pub mod prof;
#[cfg(feature = "run")]
mod repl;

#[cfg(feature = "core")]
use std::collections::BTreeSet;

#[cfg(feature = "core")]
use eml_diagnostics::has_errors;
use eml_diagnostics::{Diagnostic, FileId, SourceFiles, sort_diagnostics};

#[cfg(feature = "run")]
pub use eml_clink::{LinkError, Linked, Linker};
pub use eml_hir::{MemorySource, ModulePath, ModuleSource, ReadError};
#[cfg(feature = "run")]
pub use eml_io::{Masked, script_host, stdio_host};
#[cfg(feature = "run")]
pub use eml_native::{Options, execute};
#[cfg(feature = "gui")]
pub use eml_runtime::gui::{Backend, Script, park as gui_park};
#[cfg(feature = "run")]
pub use eml_sched::config::{Finished, RunConfig, RunStats, Sched};
#[cfg(feature = "run")]
pub use eml_sched::doorbell::Doorbell;
#[cfg(feature = "run")]
pub use eml_sched::driver::{Clock, Signal, VirtualSignal};
#[cfg(feature = "run")]
pub use eml_sched::error::{RunFault, RuntimeError, SourceLocation};
#[cfg(feature = "gui")]
pub use eml_sched::park::ParkFactory;
#[cfg(feature = "run")]
pub use eml_sched::{Control, HostRef, Limits, Stop};
pub use eml_syntax::{InputStatus, input_status};
pub use fs_provider::FsProvider;
#[cfg(feature = "run")]
pub use repl::{Closed, Evaluated, Outcome, Repl, Typed};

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
    /// 読み込んだすべてのモジュールの `link` の item に書いた文字列。`eml run` は、どれにも合わない `--link` の KEY を
    /// 断る (docs/spec/native.md の「`--link`」)。
    pub link_keys: BTreeSet<String>,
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
    pub fn load(entry_path: &str, entry_text: &str, source: &dyn ModuleSource) -> Session {
        Session::new(eml_hir::load(entry_path, entry_text, source))
    }

    /// 標準ライブラリを`(ファイル名, 本文)`の並びに差し替えて読む。標準ライブラリの中のitemの扱いを確かめるテストの
    /// ためのインターフェースである。並びの条件は`eml_hir::load_with_std`と同じである。
    ///
    /// # Safety
    ///
    /// P5: 差し替えた標準ライブラリのどの`extern`の宣言も、組み込みの表の行が前提にする型を持つ。標準ライブラリを
    /// 差し替えることは、信頼するコードを差し替えることである。externの行は標準ライブラリのシグネチャの型の値を
    /// 受け取り、差し替えた宣言を表と比べるものはない (docs/spec/lir.mdの「エンジンの約束」)。
    pub unsafe fn load_with_std(
        std: &[(&str, &str)],
        entry_path: &str,
        entry_text: &str,
        source: &dyn ModuleSource,
    ) -> Session {
        Session::new(eml_hir::load_with_std(std, entry_path, entry_text, source))
    }

    /// セッションの受け付けた入力と今の入力を、入力ごとのモジュールとして読む
    /// (docs/spec/modules.mdの「REPL のセッション」)。`file`は`:load`のファイル名で、なければ`None`である。
    /// 返す`ImportCache`は、この読み込みで新しく読んだモジュールで、入力を受け付けなかったときも、その入力のプログラムを
    /// 実行系に読み込んだなら、呼ぶ側は足す。
    pub fn load_session(
        inputs: &[eml_hir::SessionInput],
        file: Option<&str>,
        source: &dyn ModuleSource,
        cache: &eml_hir::ImportCache,
    ) -> (Session, eml_hir::ImportCache) {
        let (loaded, diagnostics, read) =
            eml_hir::load_session(eml_hir::STD, inputs, file, source, cache);
        (Session::new((loaded, diagnostics)), read)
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

    /// Prelude の番号。Prelude の範囲を指す診断を確かめるのに使う。
    pub fn prelude(&self) -> FileId {
        self.loaded.prelude
    }

    /// エントリのファイルの番号。`main` がないことの診断はここを指す。
    pub fn entry(&self) -> FileId {
        self.loaded.entry
    }

    /// 読み込んだモジュールの名前。番号の順で、Prelude、エントリ (`Main`) の後に、import を幅優先でたどって見つけた順の
    /// モジュールが並ぶ。
    pub fn module_names(&self) -> impl Iterator<Item = &str> {
        self.loaded
            .modules
            .iter()
            .map(|module| module.name.as_str())
    }

    /// 出どころがユーザーのモジュールの名前。エントリ (`Main`) と、import でたどった依存先である。標準ライブラリはいつも
    /// 読み込むので、UI テストの harness は 1ファイルのテストが import していないことをこれで確かめる。
    pub fn user_module_names(&self) -> impl Iterator<Item = &str> {
        self.loaded
            .modules
            .iter()
            .filter(|module| module.origin == eml_hir::ModuleOrigin::User)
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
        sort_diagnostics(&mut diagnostics);
        Checked {
            program,
            typed,
            diagnostics,
        }
    }

    /// reuse の後の LIR を作る。
    #[cfg(feature = "core")]
    pub fn compile(&self) -> Compiled<eml_lir::Trusted> {
        // SAFETY: `compile_with`は、このセッションのプログラムで診断に誤りがないものにだけ`lower`を呼ぶ
        self.compile_with(|input| unsafe { lower_trusted(input) })
    }

    /// 検査が通れば、`lower` で IR を作る。パスの順番は `eml_core_ir` と `eml_lir` だけが知るので、IR を作る関数を
    /// 受け取る。テストは `eml_core_ir::lower_until` や `core_until` を渡して、確かめたいパスの直後で止める。
    #[cfg(feature = "core")]
    pub fn compile_with<P>(&self, lower: impl FnOnce(eml_core_ir::Input) -> P) -> Compiled<P> {
        let Checked {
            program,
            typed,
            mut diagnostics,
        } = self.check();
        let link_keys = program
            .modules
            .iter()
            .flat_map(|(_, module)| &module.items.links)
            .map(|link| link.library.written().to_string())
            .collect();
        // `main` がないことは実行するときだけ誤りにする。`main` を持たないファイルも検査できるようにするため (docs/spec/types.md)
        let main = program.main();
        if main.is_none() {
            diagnostics.push(eml_types::missing_main(self.loaded.entry));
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
            link_keys,
        }
    }
}

/// エンジンに渡すLIRを作るただ1つの関数。`Trusted::new`を呼ぶのはここだけにする。
/// verifierが拒むプログラムはコンパイラの誤りなので、どのビルドでもpanicする。
///
/// # Safety
///
/// `input`は、このセッションが自分のパイプラインで検査した、誤りのないプログラムである。呼ぶ側は、診断に誤りがない
/// ことを確かめてから呼ぶ。
#[cfg(feature = "core")]
pub(crate) unsafe fn lower_trusted(input: eml_core_ir::Input) -> eml_lir::Trusted {
    let program = eml_core_ir::lower(input);
    // SAFETY: 呼ぶ側がこの関数の約束を守り、LIRはコンパイラ自身のパイプラインが作る。verifierが確かめられない
    // 「実行の前提」はこのパイプラインが守る (docs/spec/lir.mdの「エンジンの約束」)
    unsafe { eml_lir::Trusted::new(program) }
        .unwrap_or_else(|error| panic!("internal error: invalid LIR: {error}"))
}

/// `eml run`の既定の上限。確保量は物理メモリの80%で、機械を使い切る前に分かる誤りで止める。物理メモリを読めないOSでは
/// 上限を置かない。`evv`はヒープの物体なので、確保量の上限で抑えられる(docs/spec/object-model.mdの「実行の制御」)。
/// 呼び出しの深さはworkerのスタックの大きさで抑える(docs/spec/native.mdの「安全点」)。
#[cfg(feature = "run")]
pub fn default_limits() -> Limits {
    let max_bytes = physical_memory().map_or(usize::MAX, |bytes| bytes / 5 * 4);
    Limits {
        max_bytes,
        ..Limits::default()
    }
}

/// `eml repl`の上限。確保量は物理メモリの40%である。回復は写す間に古いヒープと写しを同時に持つので、合わせて
/// `eml run`と同じ80%に収める (docs/spec/repl.mdの「コマンドライン」)。
#[cfg(feature = "run")]
pub fn repl_limits() -> Limits {
    Limits {
        max_bytes: physical_memory().map_or(usize::MAX, |bytes| bytes / 5 * 2),
        ..default_limits()
    }
}

/// `run`を`Options.stack`の大きさの始めたスレッドで動かし、終わるまで待つ。`eml run`と`eml repl`と`Repl`のテストが使う。
/// 最初のスレッドは待つだけなので、待つ間SIGINTとSIGTERMを塞ぐ。始めたスレッドはrunを呼ぶスレッドである。分かれた席の
/// run (`eml run`) では、`eml_sched`のrunの手順がworker 0を始めた後にそのスレッドで2つを塞ぐ。合わせた席のrun
/// (`eml repl`と`Repl`のテスト) では、そのスレッドがworker 0なので塞がず、シグナルを受けるのはそのスレッドである
/// (docs/spec/scheduler.mdの「runの手順」、docs/spec/native.mdの「セッション」)。
/// 始めたスレッドのpanicは、塞ぎを戻した後に最初のスレッドでもう一度起こし、runが最初のスレッドで動いたときと同じ
/// 終わり方にする。
#[cfg(feature = "run")]
pub fn on_the_run_thread<T: Send>(run: impl FnOnce() -> T + Send) -> std::io::Result<T> {
    eml_io::thread_scope(|threads| {
        // 始めたスレッドは、最初のスレッドが2つを塞ぐまで何も動かさない。始める前に塞ぐと、新しいスレッドとそれが
        // 始めるworker 0が塞ぎを受け継ぐ。動き出してから塞ぐと、runの間にシグナルが最初のスレッドへ行きうる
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

/// `eml_heap`はvstdだけに依存したままにするため、OSに問い合わせるのはここである。`src/`の`unsafe`の呼び出しは、
/// この関数、`lower_trusted`、`Session::compile`、`Repl::evaluate`、`Repl::run`、binの
/// `interrupt`モジュールと`terminal.rs`の`stdout_width`の中だけに置く。`unsafe fn`は`Session::load_with_std`と
/// `lower_trusted`だけである。
#[cfg(all(feature = "run", unix))]
fn physical_memory() -> Option<usize> {
    // sysconf は名前のほかに前提を持たず、読めなければ -1 を返す
    let (pages, page_size) = unsafe {
        (
            libc::sysconf(libc::_SC_PHYS_PAGES),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    usize::try_from(pages)
        .ok()?
        .checked_mul(usize::try_from(page_size).ok()?)
        .filter(|&bytes| bytes > 0)
}

#[cfg(all(feature = "run", windows))]
fn physical_memory() -> Option<usize> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // MEMORYSTATUSEX は全部が整数なので、零で埋めてよい。呼ぶ前に dwLength を入れる決まりで、失敗すれば 0 を返す
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 {
        return None;
    }
    usize::try_from(status.ullTotalPhys)
        .ok()
        .filter(|&bytes| bytes > 0)
}

#[cfg(all(feature = "run", not(any(unix, windows))))]
fn physical_memory() -> Option<usize> {
    None
}
