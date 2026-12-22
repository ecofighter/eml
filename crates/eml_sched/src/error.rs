//! 実行時エラー (docs/spec/lir.mdの「実行時エラー」)。表示はCLIとUIテストが使う文言である。`eml_cli`はこの型を
//! 再公開する (docs/spec/scheduler.mdの「runの手順」)。

use std::fmt;

use eml_heap::{ArithFault, Fault, HeapError, Stop};

use crate::cells::CellFault;
pub use crate::cells::{CodeAt, Slot, Trace};

#[derive(Debug, PartialEq, Eq)]
pub enum RunFault {
    /// extern、基本操作、ヒープの操作の誤り。
    Extern(Fault),
    /// 捕まえる`try_panic`のない利用者の`panic`と、その文言 (docs/spec/native.mdの「externの失敗」)。
    Panicked(String),
    /// 安全点で、割り込みか上限で止めた。
    Stopped(Stop),
    /// verifier を通った IR では起きないはずの誤り。
    Internal(&'static str),
    /// 実行待ちのタスクも時間の待ちもないのに、終わっていないタスクがある (docs/spec/io.md の「時計と driver」)。
    Deadlock,
    /// I/O の driver を作れなかったか、driver が壊れた (docs/spec/io.md の「時計と driver」)。
    Driver(String),
    /// runのスレッドを始められなかった。driverの誤りではない (docs/spec/scheduler.mdの「runの手順」)。
    Spawn(String),
    /// メインのworkerの`Park`が、自分の待ちの誤りを返した (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
    Park(String),
}

/// `quiesce`の後にもdriverが保留の操作を残したときの、`RunFault::Driver`の文。そのdriverはどのヒープにも触れる前に
/// 落とす (docs/spec/io.mdの「時計と driver」)。
pub const KEPT_PENDING: &str = "the driver kept pending ops after quiesce";

/// デッドロックの文言。関数の名前と位置は内部のコードとスケジュールで変わるので付けない。
const DEADLOCK: &str = "deadlock: every task is waiting and no timer is pending";

impl fmt::Display for RunFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunFault::Extern(fault) => write!(f, "{fault}"),
            RunFault::Panicked(message) => write!(f, "panicked: {message}"),
            RunFault::Stopped(stop) => write!(f, "{stop}"),
            RunFault::Internal(what) => write!(f, "internal error: {what}"),
            RunFault::Deadlock => f.write_str(DEADLOCK),
            RunFault::Driver(error) => write!(f, "the I/O driver failed: {error}"),
            RunFault::Spawn(error) => write!(f, "cannot start a worker thread: {error}"),
            RunFault::Park(error) => write!(f, "the main worker's park failed: {error}"),
        }
    }
}

impl From<Fault> for RunFault {
    fn from(fault: Fault) -> RunFault {
        RunFault::Extern(fault)
    }
}

impl From<HeapError> for RunFault {
    fn from(error: HeapError) -> RunFault {
        RunFault::Extern(Fault::Heap(error))
    }
}

impl From<ArithFault> for RunFault {
    fn from(fault: ArithFault) -> RunFault {
        RunFault::Extern(Fault::Arith(fault))
    }
}

impl From<CellFault> for RunFault {
    fn from(fault: CellFault) -> RunFault {
        match fault {
            CellFault::Heap(error) => error.into(),
            CellFault::Internal(what) => RunFault::Internal(what),
        }
    }
}

impl From<Stop> for RunFault {
    fn from(stop: Stop) -> RunFault {
        RunFault::Stopped(stop)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLocation {
    pub path: String,
    pub line: u32,
    pub column: u32,
}

/// 記録の枠の数。内側の`TRACE_SLOTS - TRACE_SLOTS / 4`枠と、外側の`TRACE_SLOTS / 4`枠である
/// (docs/spec/native.mdの「バックトレース」)。
pub const TRACE_SLOTS: usize = 64;

/// 解いたバックトレースのフレーム1つ。`user`は利用者のフレームであることである。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceFrame {
    pub name: String,
    pub at: Option<SourceLocation>,
    pub user: bool,
}

/// 解いたバックトレースの1行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceLine {
    /// 続けて`times`回現れたフレームの組。組は内側から順に並ぶ。インライン化で1つの枠に入った複数のフレームは、
    /// 2回以上続いたときだけ組のまま残る (docs/spec/native.mdの「バックトレース」)。
    Frames { frames: Vec<TraceFrame>, times: u32 },
    /// 省いたフレーム。
    Gap,
}

/// 解いたバックトレース。行は内側から順に並び、少なくとも1つのフレームを持つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backtrace {
    lines: Vec<TraceLine>,
}

impl Backtrace {
    /// 内側から順の行をまとめたバックトレース。1回だけ現れた組は1フレームずつの行に分ける。同じフレームの組が続けば
    /// 回数を足して1行にし、続く`Gap`を1つにし、先頭の`Gap`を除く。フレームが残らなければ`None`である
    /// (docs/spec/native.mdの「バックトレース」)。
    pub fn new(lines: impl IntoIterator<Item = TraceLine>) -> Option<Backtrace> {
        let mut folded: Vec<TraceLine> = Vec::new();
        let mut push = |line: TraceLine| match (folded.last_mut(), line) {
            (None | Some(TraceLine::Gap), TraceLine::Gap) => {}
            (_, TraceLine::Frames { frames, .. }) if frames.is_empty() => {}
            (
                Some(TraceLine::Frames { frames, times }),
                TraceLine::Frames {
                    frames: next,
                    times: more,
                },
            ) if *frames == next => *times = times.saturating_add(more),
            (_, line) => folded.push(line),
        };
        for line in lines {
            match line {
                TraceLine::Frames { frames, times: 1 } if frames.len() > 1 => {
                    for frame in frames {
                        push(TraceLine::Frames {
                            frames: vec![frame],
                            times: 1,
                        });
                    }
                }
                line => push(line),
            }
        }
        folded
            .iter()
            .any(|line| matches!(line, TraceLine::Frames { .. }))
            .then_some(Backtrace { lines: folded })
    }

    /// 内側から順の行。
    pub fn lines(&self) -> &[TraceLine] {
        &self.lines
    }
}

/// 利用者のフレームのうち最も内側のものに付ける印。最初の行なら付けない。
const NEAREST_USER: &str = "  <- nearest user frame";

impl fmt::Display for Backtrace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut rows = 0usize;
        let mut row = |f: &mut fmt::Formatter<'_>| -> Result<usize, fmt::Error> {
            rows += 1;
            if rows > 1 {
                f.write_str("\n")?;
            }
            Ok(rows)
        };
        let mut marked = false;
        for line in &self.lines {
            match line {
                TraceLine::Gap => {
                    row(f)?;
                    f.write_str("  ...")?;
                }
                TraceLine::Frames { frames, times } => {
                    for frame in frames {
                        let at_row = row(f)?;
                        write!(f, "  at {}", frame.name)?;
                        if let Some(at) = &frame.at {
                            write!(f, " ({}:{}:{})", at.path, at.line, at.column)?;
                        }
                        if frames.len() == 1 && *times >= 2 {
                            write!(f, " ({times} times)")?;
                        }
                        if frame.user && !marked {
                            marked = true;
                            if at_row > 1 {
                                f.write_str(NEAREST_USER)?;
                            }
                        }
                    }
                    if frames.len() > 1 && *times >= 2 {
                        row(f)?;
                        write!(f, "  (the {} frames above, {times} times)", frames.len())?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// 誤りが持つバックトレース。実行系が記録した生の値か、エンジンが出どころの表で解いた行である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trail {
    Raw(Trace),
    Lines(Backtrace),
}

#[derive(Debug, PartialEq, Eq)]
pub enum RuntimeError {
    /// `trace`はdebugモードの捕まえない失敗が記録したバックトレースで、`Display`には出ない
    /// (docs/spec/native.mdの「バックトレース」)。
    Fault {
        fault: RunFault,
        function: String,
        at: Option<SourceLocation>,
        trace: Option<Box<Trail>>,
    },
    /// 検査モードで、終わったときに残っていた物体の種類の名前と数。
    Leak(Vec<(String, u64)>),
    /// すべてのタスクが待ち、満ちるタイマーもない。関数の名前も位置も持たない。
    Deadlock,
    /// 続けられる誤り`cause`の後の回復が`reason`で失敗した。根から届く物体を写せなかったか、検査モードで回復の後の
    /// ヒープの不変条件が崩れていた (docs/spec/object-model.mdの「回復」)。
    Unrecovered {
        cause: Box<RuntimeError>,
        reason: HeapError,
    },
}

impl RuntimeError {
    /// 割り込みで止まったか。安全点で止めたときと、ハンドルの読みの中で止めたときの両方で真になる。CLI が終了コードを
    /// 決めるために使う。
    pub fn interrupted(&self) -> bool {
        matches!(
            self,
            RuntimeError::Fault {
                fault: RunFault::Stopped(Stop::Interrupted)
                    | RunFault::Extern(Fault::Stopped(Stop::Interrupted)),
                ..
            }
        )
    }

    /// 終了の求め (unix の SIGTERM と、Windows のコンソールを閉じることとシャットダウン) で止まったか。
    /// `interrupted` と同じく、安全点で止めたときと、ハンドルの読みの中で止めたときの両方で真になる。CLI が終了コードを決めるために使う。
    pub fn terminated(&self) -> bool {
        matches!(
            self,
            RuntimeError::Fault {
                fault: RunFault::Stopped(Stop::Terminated)
                    | RunFault::Extern(Fault::Stopped(Stop::Terminated)),
                ..
            }
        )
    }

    /// 解いたバックトレース。`trace`が解いた行のときだけ`Some`で、回復の失敗では元の誤りのものである。
    pub fn backtrace(&self) -> Option<&Backtrace> {
        match self {
            RuntimeError::Fault { trace, .. } => match trace.as_deref() {
                Some(Trail::Lines(lines)) => Some(lines),
                _ => None,
            },
            RuntimeError::Unrecovered { cause, .. } => cause.backtrace(),
            _ => None,
        }
    }

    /// 続けて実行できない誤りか。ヒープの誤り (根の誤った読み書き`RootMisuse`を含む) と内部の誤りと、中身をエンジンが
    /// 持つ失敗`Fault::Engine`の後と、回復が失敗した後は、ヒープを信用できない。driverの誤りの後は、そのマシンの
    /// I/Oを信用することも続けることもできない。
    /// driverを作れなかったときも、runのスレッドを始められなかったときも、そのrunではI/Oを動かせないので同じに扱う。
    /// コードを追記するエンジンはこの後の入力を受け付けない (docs/spec/lir.mdの「追記」と
    /// docs/spec/io.mdの「時計とdriver」)。
    pub fn is_broken(&self) -> bool {
        matches!(
            self,
            RuntimeError::Fault {
                fault: RunFault::Internal(_)
                    | RunFault::Driver(_)
                    | RunFault::Spawn(_)
                    | RunFault::Extern(Fault::Heap(_) | Fault::Engine),
                ..
            } | RuntimeError::Unrecovered { .. }
        )
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RuntimeError::Fault {
                fault,
                at: Some(at),
                ..
            } => write!(f, "{fault}\n  at {}:{}:{}", at.path, at.line, at.column),
            RuntimeError::Fault {
                fault,
                function,
                at: None,
                ..
            } => write!(f, "{fault} in `{function}`"),
            RuntimeError::Leak(live) => {
                let parts: Vec<String> =
                    live.iter().map(|(name, n)| format!("{n} {name}")).collect();
                write!(
                    f,
                    "memory leak: objects were not freed: {}",
                    parts.join(", ")
                )
            }
            RuntimeError::Deadlock => f.write_str(DEADLOCK),
            RuntimeError::Unrecovered { cause, reason } => {
                write!(f, "{cause}\nrecovery failed: {reason}")
            }
        }
    }
}

impl std::error::Error for RuntimeError {}
