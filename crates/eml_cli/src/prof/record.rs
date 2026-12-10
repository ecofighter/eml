//! プロファイル用のビルドの記録 (docs/spec/profile.mdの「コマンド」)。記録を始め、runのスレッドで
//! `execute_with`を呼ぶ。そのコールバックが`Load`の記録を書く。runが入口のthunkを定義し終えてから、コードに入る前に
//! 書くので、`Load`はその読み込みのコードのどの採取よりも前にある。

use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;

use eml_prof::{Recording, Refused};
use eml_sched::run::Phase;

use super::{Load, Profile, Profiled, Refusal};
use crate::{Finished, HostRef, Linked, Options, RunConfig, RuntimeError, on_the_run_thread};

/// `--prof`のrun。リンクの後に呼ぶ。だから記録が読む写像の一覧には、リンクしたライブラリが入る。ライブラリの初期化が
/// SIGPROFを持てば、ここで断る。記録はrunがどう終わっても閉じる。runの`exit`の経路と実行時エラーも、ここへ戻る。
pub fn profile(
    profile: &Profile,
    program: &eml_lir::Trusted,
    linked: &Linked,
    config: &RunConfig,
    host: HostRef,
    options: Options,
    on_a_started_thread: bool,
) -> Result<Profiled, Refusal> {
    let file = Box::new(Lazy {
        path: profile.file.clone(),
        file: None,
    });
    let recording = match Recording::start(file, profile.hz, &Phase::NAMES) {
        Ok(recording) => recording,
        Err(reason) => return Err(refusal(&reason)),
    };
    let config = config
        .clone()
        .with_origins(true)
        .with_prof(recording.sampler());
    let run = || record(program, linked, &config, host, options, &recording);
    let (result, loaded) = if on_a_started_thread {
        match on_the_run_thread(run) {
            Ok((result, loaded)) => (Ok(result), loaded),
            // runが始まらなかったので、`Load`の記録はない
            Err(error) => (Err(error), Ok(())),
        }
    } else {
        let (result, loaded) = run();
        (Ok(result), loaded)
    };
    let finished = recording.finish();
    Ok(Profiled {
        result,
        written: loaded.and(finished),
    })
}

/// `config`のrunを`execute_with`で動かし、コールバックで`Load`の記録を書く。`config`は出どころの表を求め、
/// `recording`のsamplerを持つ。2つめの値は`Load`の書き込みの誤りで、runは止めずに終わりに報告する。
pub fn record(
    program: &eml_lir::Trusted,
    linked: &Linked,
    config: &RunConfig,
    host: HostRef,
    options: Options,
    recording: &Recording,
) -> (Result<Finished, RuntimeError>, io::Result<()>) {
    let mut loaded = Ok(());
    let result = eml_native::execute_with(program, linked, config, host, options, |machine| {
        loaded = match Load::of(machine).map(|load| load.encode()) {
            Some(Some(payload)) => recording.load(&payload),
            Some(None) => Err(io::Error::other("the Load record is larger than 4 GiB")),
            None => Err(io::Error::other("the load has no origins table")),
        };
    });
    (result, loaded)
}

/// 記録を始められなかった理由の終了コードとメッセージ。samplerのないtargetは使い方の誤りで、そのほかはこの実行の
/// 失敗である (docs/spec/profile.mdの「コマンド」)。
pub fn refusal(reason: &Refused) -> Refusal {
    let (code, message) = match reason {
        Refused::Unsupported => (2, "`--prof` is not supported on this machine".to_string()),
        Refused::Owned => (
            1,
            "cannot record a profile: SIGPROF already has a handler".to_string(),
        ),
        Refused::Stack => (
            1,
            "cannot record a profile: the kernel's signal frame is too large".to_string(),
        ),
        Refused::Io(error) => match error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<Uncreated>())
        {
            Some(uncreated) => (1, uncreated.to_string()),
            None => (1, format!("cannot record a profile: {error}")),
        },
    };
    Refusal { code, message }
}

/// 最初の書き込みでFILEを作る出力。`Recording::start`はSIGPROFのハンドラを入れてから`Header`を書くので、記録を
/// 断るときはFILEを作らず、そのパスにある前のプロファイルも消さない。
struct Lazy {
    path: PathBuf,
    file: Option<File>,
}

impl Lazy {
    fn file(&mut self) -> io::Result<&mut File> {
        let file = match self.file.take() {
            Some(file) => file,
            None => File::create(&self.path).map_err(|error| {
                io::Error::new(
                    error.kind(),
                    Uncreated {
                        path: self.path.clone(),
                        error,
                    },
                )
            })?,
        };
        Ok(self.file.insert(file))
    }
}

impl Write for Lazy {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file()?.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.file {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }
}

/// FILEを作れなかった誤り。`refusal`はこれを見分け、記録の誤りでなく作れなかったファイルとして報告する。
#[derive(Debug)]
struct Uncreated {
    path: PathBuf,
    error: io::Error,
}

impl std::fmt::Display for Uncreated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cannot create `{}`: {}", self.path.display(), self.error)
    }
}

impl std::error::Error for Uncreated {}
