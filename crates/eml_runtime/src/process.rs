//! プロセスの層。`eml run`と`eml repl`が、上限、workerの数、シグナルのハンドラ、runの設定、runの結果の終了コードを
//! ここから取る (docs/spec/scheduler.mdの「上限と割り込み」)。

use std::sync::Arc;

use eml_heap::{Control, Limits};
use eml_io::interrupt::{self, Mode};
use eml_io::{Clock, Doorbell};
use eml_sched::config::{Finished, RunConfig};
use eml_sched::error::RuntimeError;
#[cfg(feature = "gui")]
use eml_sched::park::ParkFactory;

#[cfg(feature = "gui")]
use crate::gui::Backend;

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

#[cfg(test)]
mod tests {
    use eml_heap::Stop;
    use eml_sched::error::RunFault;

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
}
