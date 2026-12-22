//! 実行時エラー (docs/spec/lir.mdの「実行時エラー」)。表示はCLIとUIテストが使う文言である。`eml_cli`はこの型を
//! 再公開する (docs/spec/scheduler.mdの「runの手順」)。

use std::fmt;

use eml_heap::{ArithFault, Fault, HeapError, Stop};

use crate::cells::CellFault;
pub use crate::cells::CodeAt;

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

/// 記録の枠1つ。戻り先の番地`ra`と、それが続けて現れた回数`times`である。`ra == 0`はフレームを省いた印で、コードの
/// 番地は0にならない。番地は比べるだけで、参照外しはしない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub ra: usize,
    pub times: u32,
}

impl Slot {
    /// フレームを省いた印。
    pub const MARK: Slot = Slot { ra: 0, times: 0 };

    pub fn is_mark(&self) -> bool {
        self.ra == 0
    }
}

/// 捕まえない失敗で記録した、まだ解いていないバックトレース。枠は内側から順に並び、印を含む。`open`は、親のフレームを
/// まだ足していないことを表す (docs/spec/native.mdの「バックトレース」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trace {
    slots: Vec<Slot>,
    open: bool,
}

impl Trace {
    /// 親のフレームまで届いた記録。印でない枠がなければ`None`である。空の記録は置かない決まりのためである。
    pub fn closed(slots: Vec<Slot>) -> Option<Trace> {
        slots
            .iter()
            .any(|slot| !slot.is_mark())
            .then_some(Trace { slots, open: false })
    }

    /// 内側から順の枠。
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    /// 親のフレームをまだ足していないか。
    pub fn is_open(&self) -> bool {
        self.open
    }
}

/// 解いたバックトレースの1行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceLine {
    /// フレーム1つ。`user`は利用者のフレームであることで、`times`はそれが続けて現れた回数である。
    Frame {
        name: String,
        at: Option<SourceLocation>,
        user: bool,
        times: u32,
    },
    /// 省いたフレーム。
    Gap,
}

/// 解いたバックトレース。行は内側から順に並び、少なくとも1つの`Frame`を持つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backtrace {
    lines: Vec<TraceLine>,
}

impl Backtrace {
    /// 内側から順の行をまとめたバックトレース。同じ名前と位置の`Frame`が続けば回数を足して1行にし、続く`Gap`を1つにし、
    /// 先頭の`Gap`を除く。`Frame`が残らなければ`None`である (docs/spec/native.mdの「バックトレース」)。
    pub fn new(lines: impl IntoIterator<Item = TraceLine>) -> Option<Backtrace> {
        let mut folded: Vec<TraceLine> = Vec::new();
        for line in lines {
            match (folded.last_mut(), line) {
                (None | Some(TraceLine::Gap), TraceLine::Gap) => {}
                (
                    Some(TraceLine::Frame {
                        name, at, times, ..
                    }),
                    TraceLine::Frame {
                        name: next,
                        at: next_at,
                        times: more,
                        ..
                    },
                ) if *name == next && *at == next_at => *times = times.saturating_add(more),
                (_, line) => folded.push(line),
            }
        }
        folded
            .iter()
            .any(|line| matches!(line, TraceLine::Frame { .. }))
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
        let nearest = self
            .lines
            .iter()
            .position(|line| matches!(line, TraceLine::Frame { user: true, .. }));
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            match line {
                TraceLine::Gap => f.write_str("  ...")?,
                TraceLine::Frame {
                    name, at, times, ..
                } => {
                    write!(f, "  at {name}")?;
                    if let Some(at) = at {
                        write!(f, " ({}:{}:{})", at.path, at.line, at.column)?;
                    }
                    if *times >= 2 {
                        write!(f, " ({times} times)")?;
                    }
                    if i > 0 && nearest == Some(i) {
                        f.write_str(NEAREST_USER)?;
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
