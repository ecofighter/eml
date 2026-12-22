//! プロセスの層。`eml run`、`eml repl`、組んだアプリが、上限、workerの数、シグナルのハンドラ、runの設定、runの結果の
//! 終了コードをここから取る (docs/spec/scheduler.mdの「上限と割り込み」)。組んだアプリの始まり`start`と、そのrun
//! `run_app`もここにある (docs/spec/native.mdの「アプリの始まり」)。
#![allow(unsafe_code)]

use std::ffi::{OsString, c_char, c_int};
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

use eml_heap::{Control, HostRef, Limits};
use eml_io::interrupt::{self, Mode};
use eml_io::{Clock, Doorbell};
use eml_sched::config::{Finished, RunConfig, Seat};
use eml_sched::error::RuntimeError;
#[cfg(feature = "gui")]
use eml_sched::park::ParkFactory;

use crate::abi;
#[cfg(feature = "gui")]
use crate::gui::Backend;
use crate::image::{App, Options};
use crate::loads::Loads;
use crate::mode::Fast;
use crate::run;

/// workerの数の上限。runはworkerごとに止める語と欄を確保し、起こすときはすべての欄をたどるので、
/// 大きすぎる数は確保の失敗や遅いrunでなく使い方の誤りにする (docs/spec/stdlib.mdの「起動」)。
pub const MAX_WORKERS: usize = 1024;

/// `--workers`と`EML_WORKERS`の値。workerは1つ以上要るので、0と数でない文字列は断る (docs/spec/stdlib.mdの「起動」)。
pub fn parse_workers(text: &str) -> Result<usize, String> {
    match text.parse::<usize>() {
        Ok(0) => Err("the number of workers must be at least 1".to_string()),
        Ok(workers) if workers > MAX_WORKERS => Err(format!(
            "the number of workers must be at most {MAX_WORKERS}"
        )),
        Ok(workers) => Ok(workers),
        Err(_) => Err(format!("`{text}` is not a number of workers")),
    }
}

/// `--workers`がないときの数。`EML_WORKERS`を先に見て、なければCPUの数にする。CPUの数を読めなければ1で、
/// 上限を超えるCPUの数は上限に切る。
pub fn workers_from_env() -> Result<usize, String> {
    match std::env::var("EML_WORKERS") {
        Ok(text) => parse_workers(&text).map_err(|message| format!("EML_WORKERS: {message}")),
        Err(std::env::VarError::NotUnicode(_)) => Err("EML_WORKERS: not valid unicode".to_string()),
        Err(std::env::VarError::NotPresent) => Ok(std::thread::available_parallelism()
            .map_or(1, |cpus| usize::from(cpus).min(MAX_WORKERS))),
    }
}

/// `eml run`の既定の上限。確保量は物理メモリの80%で、機械を使い切る前に分かる誤りで止める。物理メモリを読めないOSでは
/// 上限を置かない。`evv`はヒープの物体なので、確保量の上限で抑えられる(docs/spec/object-model.mdの「実行の制御」)。
/// 呼び出しの深さはworkerのスタックの大きさで抑える(docs/spec/native.mdの「安全点」)。
pub fn default_limits() -> Limits {
    let max_bytes = eml_io::physical_memory().map_or(usize::MAX, |bytes| bytes / 5 * 4);
    Limits {
        max_bytes,
        ..Limits::default()
    }
}

/// シグナルのハンドラを入れたプロセス。ハンドラが読む`Control`と自己パイプを持ち、runの設定に同じものを渡す。
pub struct Process {
    control: Arc<Control>,
    /// 作れなかったときは`None`で、監視のスレッドは刻みでシグナルを見に行く
    /// (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)。
    doorbell: Option<Arc<Doorbell>>,
}

impl Process {
    /// `limits`の`Control`と自己パイプを作り、`eml_io::interrupt::install`でハンドラを入れる。
    ///
    /// プロセスで1回だけ呼べる。2回目の呼び出しはpanicする。unixでは、呼んだスレッドでSIGINTとSIGTERMの塞ぎを外すので、
    /// ほかのスレッドができる前か、シグナルを受けさせたいスレッドで呼ぶ (docs/spec/scheduler.mdの「上限と割り込み」)。
    pub fn install(limits: Limits, mode: Mode) -> Process {
        let control = Arc::new(Control::new(limits));
        let doorbell = interrupt::doorbell();
        interrupt::install(Arc::clone(&control), doorbell.clone(), mode);
        Process { control, doorbell }
    }

    /// ハンドラが止める語を書く`Control`。
    pub fn control(&self) -> &Arc<Control> {
        &self.control
    }

    /// 本物の時計の設定で、ハンドラと同じ`Control`と自己パイプを持つ。
    pub fn config(&self) -> RunConfig {
        let config = RunConfig::new(Clock::real()).with_control(Arc::clone(&self.control));
        match &self.doorbell {
            Some(doorbell) => config.with_doorbell(Arc::clone(doorbell)),
            None => config,
        }
    }

    /// メインのworkerのGUIの`Park`。OSの終了の操作は、シグナルと同じく実行を割り込む
    /// (docs/spec/native.mdの「GUIのPark」)。
    #[cfg(feature = "gui")]
    pub fn gui_park(&self, backend: Backend) -> ParkFactory {
        let control = Arc::clone(&self.control);
        let doorbell = self.doorbell.clone();
        crate::gui::park(
            backend,
            Arc::new(move || {
                control.interrupt();
                if let Some(doorbell) = &doorbell {
                    doorbell.ring();
                }
            }),
        )
    }
}

/// runの結果の終了コード。誤りなら`runtime error: {e}`を標準エラーに書く。シェルと同じく、`exit n`の終了コードは下の
/// 8ビットである (docs/spec/stdlib.mdの「`exit`」)。割り込みは130、`Terminate`のシグナルは143、ほかの実行時エラーは1
/// である (docs/spec/scheduler.mdの「上限と割り込み」)。
pub fn exit_code(result: &Result<Finished, RuntimeError>) -> u8 {
    match result {
        Ok(finished) => finished.exit.map_or(0, |code| (code & 255) as u8),
        Err(error) => {
            eprintln!("runtime error: {error}");
            if error.interrupted() {
                interrupt::INTERRUPT_EXIT_CODE
            } else if error.terminated() {
                interrupt::TERMINATE_EXIT_CODE
            } else {
                1
            }
        }
    }
}

/// `App.abi`が、リンクした実行系の`abi::MARK`を指さないときの内部の誤り。
const MISMATCH: &str = "the app does not match its runtime";

/// アプリの`Image`を、速いモードで、分かれた席で1回走らせる (docs/spec/native.mdの「アプリの始まり」)。`app.abi`が
/// この実行系の`abi::MARK`を指さなければ、ほかの欄を読む前に内部の誤り`MISMATCH`で断る。
///
/// # Safety
/// `app.image`と`app.doors`は、この実行系のABIのために`eml build`が書いたobjectのもので、`Loads::one(&app.image)`と
/// `app.doors.entrances(..)`の`Entrances`が、`run::run::<Fast>`の`# Safety`をすべて満たす。同じ`App`の呼び出しは
/// 重ならない。
pub unsafe fn run_app(
    app: &App,
    config: &RunConfig,
    host: HostRef,
) -> Result<Finished, RuntimeError> {
    if !std::ptr::eq(app.abi, &abi::MARK) {
        return Err(run::internal(MISMATCH));
    }
    let mut argv = vec![0u64; app.doors.argv as usize];
    let entrances = app.doors.entrances(argv.as_mut_ptr(), None);
    // SAFETY: 呼ぶ側の約束。印が合うので、docs/spec/native.mdの「ABIの識別子」の条件の下で、objectはこの実行系の
    // ABIのものである
    let loads = unsafe { Loads::one(&app.image) };
    let config = config.clone().with_seat(Seat::Separate);
    // SAFETY: 呼ぶ側の約束。`argv`は`doors.argv`語の初期化した場所で、runが終わるまで生きる
    unsafe { run::run::<Fast>(&loads, &entrances, &config, host, Options::default(), None) }
}

/// 組んだアプリの始まりのすべて。どの手順も1つの`catch_unwind`の中で動き、panicは外へ巻き戻らずに101になる。
/// panicせずに終われば、標準出力のbufferを流す。Cの`main`の下では、Rustの終わりの流しが動かないためである。返すのは
/// プロセスの終了コードである (docs/spec/native.mdの「アプリの始まり」)。
///
/// # Safety
/// `run_app`と同じ。プロセスで1回だけ、最初のスレッドで、実行系のほかのどの使い方よりも前に呼ぶ。unixでは`argv`が
/// NULで終わる`argc`個の文字列を指し、それらは呼び出しの間生きている。
pub unsafe fn start(app: &App, argc: c_int, argv: *const *const c_char) -> c_int {
    // SAFETY: 呼ぶ側の約束
    match catch_unwind(AssertUnwindSafe(|| unsafe { start_steps(app, argc, argv) })) {
        Ok(code) => {
            // runのスレッドはどれも終わっているので、標準出力のlockを待っても止まらない。流せない標準出力には、
            // 知らせる先がない
            let _ = std::io::stdout().flush();
            code
        }
        Err(payload) => {
            // panicの後はrunのスレッドが標準出力に書いたまま止まっていることがあるので、lockを取って流さない
            forget_payload(payload);
            PANICKED
        }
    }
}

/// panicのpayloadを落とす。落とし方もpanicしうるので、自分のcatchの下で落とし、その2度目のpanicのpayloadは忘れる。
/// どのpanicも`start`の外へ巻き戻らないためである。
fn forget_payload(payload: Box<dyn std::any::Any + Send>) {
    if let Err(again) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
        std::mem::forget(again);
    }
}

/// 実行系のpanicの終了コード。Rustのプロセスがpanicで終わるときと同じである。
const PANICKED: c_int = 101;

/// `start`の手順。
///
/// # Safety
/// `start`と同じ。
unsafe fn start_steps(app: &App, argc: c_int, argv: *const *const c_char) -> c_int {
    if !crate::SUPPORTED {
        eprintln!("error: native code is not supported on this machine");
        return 2;
    }
    // Windowsのnativeなbackendは、ここで記録したスレッドでだけ窓を開く
    #[cfg(feature = "gui-native")]
    eml_gui::claim_first_thread();
    if let Err(error) = eml_io::process::adopt() {
        // 標準エラーの記述子が閉じたままなら、stdは書きを捨てるので、終了コードだけが残る
        let _ = writeln!(std::io::stderr(), "error: {error}");
        return 2;
    }
    // SAFETY: 呼ぶ側の約束
    #[cfg(unix)]
    let args = unsafe { arguments(argc, argv) };
    #[cfg(not(unix))]
    let args = arguments(argc, argv);
    let workers = match workers_from_env() {
        Ok(workers) => workers,
        Err(message) => {
            eprintln!("error: {message}");
            return 2;
        }
    };
    let process = Process::install(
        Limits {
            workers,
            ..default_limits()
        },
        Mode::Run,
    );
    let config = process.config();
    #[cfg(feature = "gui-native")]
    let config = config.with_main_park(process.gui_park(Backend::Native));
    let host = eml_io::script_host(PathBuf::new(), args);
    // SAFETY: 呼ぶ側の約束
    i32::from(exit_code(&unsafe { run_app(app, &config, host) }))
}

/// プログラムの引数。`argv[0]`は除く。unixでは`argv`のバイトをそのまま使う。
///
/// # Safety
/// `argv`はNULで終わる`argc`個の文字列を指し、それらは呼び出しの間生きている。
#[cfg(unix)]
unsafe fn arguments(argc: c_int, argv: *const *const c_char) -> Vec<OsString> {
    use std::ffi::CStr;
    use std::os::unix::ffi::OsStringExt;
    (1..argc.max(0) as usize)
        .map(|i| {
            // SAFETY: 呼ぶ側の約束により、`i < argc`の`argv[i]`はNULで終わる生きた文字列である
            let arg = unsafe { CStr::from_ptr(*argv.add(i)) };
            OsString::from_vec(arg.to_bytes().to_vec())
        })
        .collect()
}

/// プログラムの引数。`argv[0]`は除く。Windowsの`argv`はANSIのコードページで書かれているので使わず、stdが
/// `GetCommandLineW`から読む引数を使う。
#[cfg(not(unix))]
fn arguments(_argc: c_int, _argv: *const *const c_char) -> Vec<OsString> {
    std::env::args_os().skip(1).collect()
}

#[cfg(test)]
mod tests {
    use eml_heap::Stop;
    use eml_sched::error::RunFault;

    use crate::image::{DoorRow, Doors, Image, NO_EFFECT, Slice};

    use super::*;

    /// ハンドラを入れずに作る。`install`はプロセスで1回だけなので、テストは欄を直に置く。
    fn process(doorbell: Option<Arc<Doorbell>>) -> Process {
        Process {
            control: Arc::new(Control::new(Limits::default())),
            doorbell,
        }
    }

    #[test]
    fn config_carries_the_handlers_control_and_doorbell() {
        let doorbell = Doorbell::new().unwrap();
        let process = process(Some(Arc::clone(&doorbell)));
        let config = process.config();
        assert!(Arc::ptr_eq(&config.control, process.control()));
        assert!(Arc::ptr_eq(config.doorbell.as_ref().unwrap(), &doorbell));
        assert!(!config.clock.is_virtual());
    }

    #[test]
    fn config_has_no_doorbell_without_one() {
        let process = process(None);
        let config = process.config();
        assert!(Arc::ptr_eq(&config.control, process.control()));
        assert!(config.doorbell.is_none());
    }

    #[test]
    fn parse_workers_takes_one_to_the_limit() {
        assert_eq!(parse_workers("1"), Ok(1));
        assert_eq!(parse_workers("1024"), Ok(MAX_WORKERS));
    }

    #[test]
    fn parse_workers_refuses_zero() {
        assert_eq!(
            parse_workers("0"),
            Err("the number of workers must be at least 1".to_string())
        );
    }

    #[test]
    fn parse_workers_refuses_more_than_the_limit() {
        assert_eq!(
            parse_workers("1025"),
            Err("the number of workers must be at most 1024".to_string())
        );
    }

    #[test]
    fn parse_workers_refuses_text() {
        assert_eq!(
            parse_workers("two"),
            Err("`two` is not a number of workers".to_string())
        );
    }

    fn finished(exit: Option<i64>) -> Result<Finished, RuntimeError> {
        Ok(Finished {
            exit,
            ..Finished::not_run()
        })
    }

    fn stopped(stop: Stop) -> Result<Finished, RuntimeError> {
        Err(RuntimeError::Fault {
            fault: RunFault::Stopped(stop),
            function: "main".to_string(),
            at: None,
            trace: None,
        })
    }

    #[test]
    fn exit_code_is_zero_without_exit() {
        assert_eq!(exit_code(&finished(None)), 0);
    }

    #[test]
    fn exit_code_keeps_the_low_eight_bits_of_exit() {
        assert_eq!(exit_code(&finished(Some(3))), 3);
        assert_eq!(exit_code(&finished(Some(256 + 7))), 7);
        assert_eq!(exit_code(&finished(Some(-1))), 255);
    }

    #[test]
    fn exit_code_is_one_for_a_runtime_error() {
        assert_eq!(exit_code(&stopped(Stop::DepthLimit)), 1);
        assert_eq!(exit_code(&Err(RuntimeError::Deadlock)), 1);
    }

    #[test]
    fn exit_code_is_130_when_interrupted() {
        assert_eq!(exit_code(&stopped(Stop::Interrupted)), 130);
    }

    #[test]
    fn exit_code_is_143_when_terminated() {
        assert_eq!(exit_code(&stopped(Stop::Terminated)), 143);
    }

    #[test]
    fn run_app_refuses_an_app_of_another_runtime() {
        // 静的な値は`abi::MARK`と1つにまとめられうるので、スタックのバイトを指す
        let byte = 0u8;
        let app = App {
            abi: std::hint::black_box(&byte),
            image: Image {
                functions: Slice::new(&[]),
                files: Slice::new(&[]),
                data: Slice::new(&[]),
                paps: Slice::new(&[]),
                entries: Slice::new(&[]),
                c: Slice::new(&[]),
                panic_effect: NO_EFFECT,
                io_effect: NO_EFFECT,
            },
            doors: Doors {
                main: DoorRow::ABSENT,
                root_result: DoorRow::ABSENT,
                start: DoorRow::ABSENT,
                resume: DoorRow::ABSENT,
                resume_io: DoorRow::ABSENT,
                job: DoorRow::ABSENT,
                result_rc: 0,
                argv: 1,
            },
        };
        let config = RunConfig::new(Clock::real());
        let host = eml_io::stdio_host(PathBuf::new());
        // SAFETY: 表はどれも空で、`run_app`は印を比べて、ほかの欄を読む前に断る
        let result = unsafe { run_app(&app, &config, host) };
        match result {
            Err(RuntimeError::Fault {
                fault: RunFault::Internal(what),
                ..
            }) => assert_eq!(what, "the app does not match its runtime"),
            other => panic!("expected the mismatch, got {other:?}"),
        }
    }
}
