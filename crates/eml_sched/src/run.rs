//! 1つのrunのworkerが分け合う状態 (docs/spec/scheduler.mdの「もの」「runの手順」「眠りと起こし」)。1つのrunの間だけ
//! ある。

use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, OnceLock};
use std::time::Duration;

use eml_heap::{Control, IoWaker, Stop, Word};
use eml_steps::board::Board;
use eml_steps::hand::Hand;
use eml_steps::idle::Effect as IdleEffect;
use eml_steps::set::Set;
use eml_steps::slot::{
    Exit, Gate, Grown, Join, Leave, Parked as Answer, Published, Rest, Ring, Rise, Slot as Kernel,
    Visit,
};
use eml_steps::verdict::{Effect as VerdictEffect, Registered};

use crate::cells::{CellRef, HostBin, Post, Registry, Shared, Woken};
use crate::config::Seat;
use crate::driver::{DriverKind, JOB_QUIESCE_LIMIT, RunClock};
use crate::error::RunFault;
use crate::job::{Job, Marked, Moved};
use crate::rank::{self, Held, Ranked};

/// runが止まった理由と、それを最初に記録したworker。
#[derive(Debug, PartialEq, Eq)]
pub struct Stopped {
    /// workerの番号で、`WorkerCore::index`が返すものである。worker `k`では`k`、メインのworkerではNである。これから自分
    /// の`Retired`を見つける必要のあるfactoryは、その番号を`Retired`に持つ。
    pub worker: u32,
    pub cause: Cause,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Cause {
    /// エンジンの`enter`が`Halt` (`Stopped`か`Panicked`) を返した。誤りはそのworkerの`Retired`にある。
    Halt,
    /// スケジューラ自身の理由。
    Fault(RunFault),
}

/// workerにループを出させるビット。`NOTICE`は知らせを取るよう求めるだけである。
pub(crate) const STOP_BITS: u32 =
    Control::INTERRUPT | Control::TERMINATE | Control::MEMORY | Control::END;

/// 1回の居残りの長さ。時計を読まずにpauseの命令の数で数え、眠りと起こしの1組の費用ほどだけ待つ。joinの居残りも探す
/// 側の居残りも、この上限で打ち切る (docs/spec/scheduler.mdの「`par`のforkとjoin」、「眠りと起こし」)。
pub(crate) const LINGER: u32 = 1000;
/// 居残りが、何も見なかった読みのたびにその後に置くpauseの数。最後の読みの後にも置く (docs/spec/scheduler.mdの
/// 「`par`のforkとjoin」、「眠りと起こし」)。
pub(crate) const PACE: u32 = 16;

/// `seen`を最大`LINGER / PACE`回読み、偽を読んだ読みの後に`PACE`回のpauseを置く。真を読んだらすぐ戻る。答えは真を読ん
/// だかである。lockを取らず、何も書かない。
pub(crate) fn linger(mut seen: impl FnMut() -> bool) -> bool {
    for _ in 0..LINGER / PACE {
        if seen() {
            return true;
        }
        for _ in 0..PACE {
            std::hint::spin_loop();
        }
    }
    false
}

/// joinの1つの区間が読んだもの (`Run::join_found`)。
enum Found {
    Value(Moved),
    Stop(Stop),
    /// 受け箱の知らせが、その通し番号の仕事の`Joined`でなかった。内部の誤りである。
    Misread,
}

/// スケジューラ自身が捕まえた巻き戻しについて記録するものと、記録を読めなかったrunの止まり。使うのはrunの手順だけで、
/// `enter`が返した`Halt`は`Cause::Halt`として記録する。
pub(crate) const PANICKED: Cause = Cause::Fault(RunFault::Internal("a worker thread panicked"));

// runのworkerのスレッドは`Run`を分け合い、知らせはその間を移る
const _: () = {
    const fn sync<T: Send + Sync>() {}
    const fn send<T: Send>() {}
    sync::<Run>();
    send::<Notice>();
};

/// ほかのworkerから受け箱に届く知らせ。運ぶ語は`Marked`と`Moved`だけである (docs/spec/scheduler.mdの「眠りと起こし」)。
pub(crate) enum Notice {
    /// `cells::Registry::start`がこのworkerを持ち主にしたタスク。`closure`はタスクの論理的なID `worker`に共有の印を
    /// 付けた閉包で、知らせが参照を1つ持つ。
    Place {
        cell: CellRef,
        worker: u32,
        closure: Marked,
    },
    /// このworkerが持ち主のタスクの起こし。継続はセルにあり、受けたworkerが取り出す。
    Wake(Woken),
    /// このworkerが持ち主のタスクの取り消し。受けたworkerが待ちを外す。
    Cancel(CellRef),
    /// このworkerの一覧で通し番号`serial`を持っていた仕事の、取られた右の子の値で、印は付いていない。これを取るのは
    /// `wait_join`だけである。
    Joined { serial: u64, value: Moved },
    /// このworkerがhostの操作の記録。持ち主が置いた操作を、このworkerが自分のdriverに出す。
    Submit(CellRef),
    /// このworkerがhostの操作の記録。このworkerが自分のdriverに取り消しを頼む。
    CancelIo(CellRef),
    /// このworkerが持ち主の操作の記録。hostが置いた結果を、このworkerが当てる。
    Completion(CellRef),
}

pub(crate) struct Run {
    control: Arc<Control>,
    /// runの登録表とそのmail。
    shared: Arc<Shared>,
    /// 最初に記録した止まりが勝つ。
    stop: Ranked<Option<Stopped>>,
    /// workerごとの、そのworkerが止まりを記録したか。記録したworkerのループだけが、これを止める事実として読む。立てるの
    /// はworker自身と、動いていないworker (そのスレッドが始まる前か、joinした後) では呼ぶスレッド、鳴らしたときにその
    /// workerのwaker (`Park`のものかdriverのもの) がpanicしたスレッド、そしてworker 0では、panicした監視のスレッドである。
    recorded: Box<[AtomicBool]>,
    /// workerごとの、その最後の取り出しが動くはずの知らせに会ったか (`Run::last_pass`)。
    left: Box<[AtomicBool]>,
    /// workerごとの、そのdriverが静止の後も保留を残したか、静止か落とすことがpanicしたか (`Retiree.driver_kept`)。
    kept: Box<[AtomicBool]>,
    /// runの時間の基準。runの間変わらない。
    clock: RunClock,
    /// テストのdriverに渡すseed。
    seed: Option<u64>,
    /// 静止が`Op::Job`を待つ予算。runのすべての静止が分け合う。
    job_budget: Duration,
    /// 最初の静止が決めた、仕事を待つ期限。
    job_deadline: OnceLock<Duration>,
    /// カーネルの状態のうちlockの外にあるもの。runの数とworkerの位置はここにあり、読み書きするのはカーネルの関数だけで
    /// ある (docs/spec/scheduler.mdの「眠りと起こし」)。
    board: Arc<Board<Job>>,
    slots: Box<[Slot]>,
    /// 起こしを渡す先の、眠りの集合。
    set: Ranked<Set<Job>>,
    /// workerがほかのworkerの開いた一覧から取った仕事。
    claims: AtomicU64,
    /// 条件変数で待った`wait_join`の呼び出しの数。1回の呼び出しにつき1回数える (docs/spec/scheduler.mdの「runの手順」)。
    join_waits: AtomicU64,
    /// 方針が準備のできた列の頭でない項を選んだ数と、`FULL_BUDGET`より短い予算が切れた数 (エントリごとに1回) の和。
    reorders: AtomicU64,
    /// `holds`が偽から真になった数と、真から偽になった数。
    holds_raised: AtomicU64,
    holds_lowered: AtomicU64,
    /// 分かれた席のrunでの、メインのworkerの欄。worker 0..N-1の後の欄Nである。
    main: Option<u32>,
    /// メインのworkerの`Park`のwaker。メインのworkerの眠った形を終えるどの起こしでも、欄の条件変数と一緒に鳴らす。
    main_waker: Option<Arc<dyn IoWaker>>,
    /// タスクを順番に置くための数。
    next_place: AtomicU64,
}

/// workerの欄。カーネルの欄 (受け箱、開いた一覧、眠った形の印) はこの欄のlockの下にある。
struct Slot {
    state: Ranked<Kernel<Notice, Job>>,
    /// 眠った形のworkerが待つ条件変数。
    ring: Condvar,
    /// このworkerのdriverのwaker。driverを作ったworkerが1回だけ書く。lockなしで読むので、鳴らす所は順位2のlockを
    /// 持たない (docs/spec/scheduler.mdの「I/Oの受け持ち」)。
    waker: OnceLock<Arc<dyn IoWaker>>,
    /// このworkerのdriverが閉じるハンドルのbin。ほかのworkerはその印を見て、このworkerを起こす。
    bin: OnceLock<Arc<HostBin>>,
}

/// 走査の1回の訪れの答え。
pub(crate) enum Visited {
    /// 仕事を取った。`serial`は、その欄での仕事の通し番号である。
    Took {
        serial: u64,
        job: Job,
        next: IdleEffect,
    },
    Empty,
    /// deckの語が読みと交換の間に変わり、何も変わっていない。同じ欄をまた訪れる。
    Raced,
}

/// `Park`の区間の答えと、カーネルが答えた次の効果。
pub(crate) enum Parked {
    /// 静かでなかった: `woken`を下ろし、workerは起きたままである。`other`: 受け箱に知らせがあるか、止まりがある。
    Awake { other: bool, next: IdleEffect },
    /// workerは眠った形になった。
    Slept { next: IdleEffect },
    /// workerは眠った形になり、それで`running`が0になった。
    Zero { next: IdleEffect },
}

/// メインのworkerの眠りの出口 (`Run::rise`) の答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Risen {
    /// 眠りを終えた。次の効果を持つ。
    Rose(IdleEffect),
    /// 眠りのままである。
    Asleep,
    /// 眠りはもう終わっていた。カーネルは何も変えていない。
    Awake,
}

/// カーネルの`grow`の答えを、runの失敗に写す。`Full`は段の数が上限に達したという答えで、どのビルドでも内部の誤りで
/// ある (docs/spec/scheduler.mdの「仕事の一覧」)。
fn grown(answer: Grown) -> Result<(), RunFault> {
    match answer {
        Grown::Grown => Ok(()),
        Grown::Full => Err(RunFault::Internal("a deck ran out of levels")),
        Grown::Misuse => Err(RunFault::Internal("a worker forks out of its turn")),
    }
}

// vstdの`PCell`は中身を落とさないので、席に休むkitとその段のセルの持ち手は、boardが取り出さなければ漏れる。ここで
// 呼べば、どの`WorkerCore`も落ちるときに手を置き終えている (docs/spec/scheduler.mdの「仕事の一覧」)。
impl Drop for Run {
    fn drop(&mut self) {
        self.board.retire();
    }
}

impl Run {
    /// `workers`個のworkerの、合わせた席のrunの状態。時間の基準は`clock`である。
    pub(crate) fn new(control: Arc<Control>, workers: usize, clock: RunClock) -> Run {
        Run::with_seat(control, workers, clock, Seat::Merged, None)
    }

    /// `workers`個のworkerとメインのworkerの、分かれた席のrunの状態。メインのworkerの`Park`のwakerは`waker`である。メイ
    /// ンのworkerは欄`workers`を取り、mailはそれに中継するシグナルを渡さない。
    pub(crate) fn separate(
        control: Arc<Control>,
        workers: usize,
        clock: RunClock,
        waker: Option<Arc<dyn IoWaker>>,
    ) -> Run {
        let run = Run::with_seat(control, workers + 1, clock, Seat::Separate, waker);
        run.shared.mail.set_main(workers as u32);
        run
    }

    fn with_seat(
        control: Arc<Control>,
        workers: usize,
        clock: RunClock,
        seat: Seat,
        waker: Option<Arc<dyn IoWaker>>,
    ) -> Run {
        let main = (seat == Seat::Separate).then(|| workers as u32 - 1);
        let (board, kernels, set) = Board::new(
            workers,
            main.unwrap_or(0) as usize,
            clock.kind() == DriverKind::Virtual,
        )
        .expect("sequence::run refuses a worker count the kernel does not accept");
        Run {
            control,
            shared: Arc::new(Shared::new(Registry::new(Vec::new(), workers))),
            stop: Ranked::new(None),
            recorded: (0..workers).map(|_| AtomicBool::new(false)).collect(),
            left: (0..workers).map(|_| AtomicBool::new(false)).collect(),
            kept: (0..workers).map(|_| AtomicBool::new(false)).collect(),
            clock,
            seed: None,
            job_budget: JOB_QUIESCE_LIMIT,
            job_deadline: OnceLock::new(),
            board,
            slots: kernels
                .into_iter()
                .map(|kernel| Slot {
                    state: Ranked::new(kernel),
                    ring: Condvar::new(),
                    waker: OnceLock::new(),
                    bin: OnceLock::new(),
                })
                .collect(),
            set: Ranked::new(set),
            claims: AtomicU64::new(0),
            join_waits: AtomicU64::new(0),
            reorders: AtomicU64::new(0),
            holds_raised: AtomicU64::new(0),
            holds_lowered: AtomicU64::new(0),
            main,
            main_waker: waker,
            next_place: AtomicU64::new(0),
        }
    }

    /// テストのdriverのseed`seed`と、静止の仕事の予算`job_budget`を持つrun。
    pub(crate) fn with_io(mut self, seed: Option<u64>, job_budget: Duration) -> Run {
        self.seed = seed;
        self.job_budget = job_budget;
        self
    }

    /// 登録表が添字ごとに最初に出すgenerationを`generations`にしたrun。セッションのrunだけが、前のrunの
    /// `Registry::next_generations`を渡す (docs/spec/tasks.mdの「セルと登録表」)。
    pub(crate) fn with_generations(self, generations: Vec<u32>) -> Run {
        if !generations.is_empty() {
            *rank::registry(&self.shared) = Registry::new(generations, self.slots.len());
        }
        self
    }

    /// 判定が仮想の時計の規則で動くか。渡されたdriverの時計は、眠るdriverとして本物の時計の規則で扱う。
    pub(crate) fn virtual_clock(&self) -> bool {
        self.clock.kind() == DriverKind::Virtual
    }

    pub(crate) fn clock(&self) -> &RunClock {
        &self.clock
    }

    pub(crate) fn seed(&self) -> Option<u64> {
        self.seed
    }

    /// runの時間の基準からdriverを作れるか。渡されたdriverのrunは、そのdriverのほかに作らない。
    pub(crate) fn makes_drivers(&self) -> bool {
        !matches!(self.clock, RunClock::Injected)
    }

    /// worker `k`のタスクが新しいハンドルを作る操作のhost。本物の時計ではworker自身、ほかの時計ではworker 0である
    /// (docs/spec/scheduler.mdの「I/Oの受け持ち」)。
    pub(crate) fn io_worker(&self, k: u32) -> u32 {
        match self.clock.kind() {
            DriverKind::Real => k,
            DriverKind::Virtual | DriverKind::Injected => 0,
        }
    }

    /// 2つ以上の欄があり、各workerが自分のdriverのhostになるrunか。そのrunでは、worker 0のdriverがrunのすべての操作を
    /// 持つとは限らない。
    pub(crate) fn hosts_apart(&self) -> bool {
        self.slots.len() > 1 && self.clock.kind() == DriverKind::Real
    }

    /// worker `k`がdriverを作った。そのwakerとbinを欄に置く。runに1回だけ書く。
    pub(crate) fn publish(&self, k: u32, waker: Arc<dyn IoWaker>, bin: Arc<HostBin>) {
        let slot = &self.slots[k as usize];
        let _ = slot.waker.set(waker);
        let _ = slot.bin.set(bin);
    }

    /// worker `k`のdriverのbin。
    pub(crate) fn bin(&self, k: u32) -> Option<&Arc<HostBin>> {
        self.slots[k as usize].bin.get()
    }

    /// worker `k`が、ほかのhostのbinに積んだハンドルの印を見て、まだ誰も起こしていなければそのhostを起こす。hostは自分の
    /// 集める地点でしかbinを空にしないためである。どのlockも持たずに呼ぶ (docs/spec/scheduler.mdの「I/Oの受け持ち」)。
    pub(crate) fn ring_hosts(&self, k: u32) {
        for (h, slot) in self.slots.iter().enumerate() {
            if h != k as usize
                && let Some(bin) = slot.bin.get()
                && bin.take_ring()
            {
                self.wake(h as u32);
            }
        }
    }

    /// 静止で仕事を待てる残り。runの最初の静止が期限を決め、ほかのworkerはそれを分け合う。
    pub(crate) fn job_wait(&self, now: Duration) -> Duration {
        self.job_deadline
            .get_or_init(|| now.saturating_add(self.job_budget))
            .saturating_sub(now)
    }

    /// worker `k`のdriverが保留を残したか、静止か落とすことがpanicした。
    pub(crate) fn keep(&self, k: u32) {
        self.kept[k as usize].store(true, Ordering::Relaxed);
    }

    pub(crate) fn kept(&self, k: u32) -> bool {
        self.kept[k as usize].load(Ordering::Relaxed)
    }

    /// driverが保留を残した最初のworker。
    pub(crate) fn first_kept(&self) -> Option<u32> {
        (0..self.workers()).find(|&k| self.kept(k))
    }

    pub(crate) fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    /// 止まりがまだ記録されていなければ、`cause`を記録する。どちらでも`worker`の`recorded`を立てる。止まりのlockの
    /// ほかは取らないので、wakerのpanicを記録する`ring`のように、順位2のlockを持たない所から呼ぶ。
    pub(crate) fn record(&self, worker: u32, cause: Cause) {
        let mut stop = self.stop.hold();
        if stop.is_none() {
            *stop = Some(Stopped { worker, cause });
        }
        self.recorded[worker as usize].store(true, Ordering::Relaxed);
    }

    /// worker `worker`が止まりを記録した。そのworkerは次の手順でループを出る。ほかのworkerはこれを読まず、ENDで出る
    /// (docs/spec/scheduler.mdの「workerのループ」)。
    pub(crate) fn stopped(&self, worker: u32) -> bool {
        self.recorded[worker as usize].load(Ordering::Relaxed)
    }

    /// ループが出た理由を、止まりがまだ記録されていなければ記録する。`bits`は、ループが`Stop`の手順のために読んだ止める
    /// 語である。順は`eml_heap`の`stop_reason`と同じで、語は読み直さない。その間にほかのスレッドが語を変えうるからである。
    /// ENDだけでは何も記録しない。ENDは理由にならない。立てた者が理由を記録したか、runが成功したか、runの外から立った
    /// かのどれかで、最後のものは`finish`が内部の誤りにするからである (docs/spec/scheduler.mdの「workerのループ」と
    /// 「runの終わり」)。
    pub(crate) fn record_bits(&self, worker: u32, bits: u32) {
        match stop_of(bits) {
            Some(Stop::Ended) | None => {}
            Some(stop) => self.record(worker, Cause::Fault(RunFault::Stopped(stop))),
        }
    }

    pub(crate) fn take_stop(&self) -> Option<Stopped> {
        self.stop.hold().take()
    }

    /// 止まりが記録されている。
    pub(crate) fn has_stop(&self) -> bool {
        self.stop.hold().is_some()
    }

    /// ループが戻った後の、worker `k`の最後の取り出し。受け箱を1回取り出し、そこに動くはずの知らせがあったか、`ready`
    /// が成り立つ (worker 0でないworkerの実行待ちの列が空でない) かを書く。カーネルが取り出しを断ったときのほかは何も
    /// 記録せず、知らせはその語に触れずに落とす (docs/spec/scheduler.mdの「runの終わり」)。
    pub(crate) fn last_pass(&self, k: u32, ready: bool) {
        let notices = match self.take_notices(k) {
            Ok(notices) => notices,
            Err(fault) => {
                self.record(k, Cause::Fault(fault));
                Vec::new()
            }
        };
        let would_run = !notices.is_empty() && {
            let mut registry = rank::registry(&self.shared);
            notices.iter().any(|notice| runs(notice, &mut registry, k))
        };
        if ready || would_run {
            self.left[k as usize].store(true, Ordering::Relaxed);
        }
    }

    /// 最後の取り出しが動くはずの知らせに会った最初のworker。
    pub(crate) fn counted_left(&self) -> Option<u32> {
        (0..self.workers()).find(|&k| self.left[k as usize].load(Ordering::Relaxed))
    }

    /// 開いた一覧かdeckにまだ仕事がある最初のworker。各一覧はその欄の区間で読み、deckはその語を1回読む。
    pub(crate) fn open_left(&self) -> Option<u32> {
        (0..self.workers())
            .find(|&k| self.state(k as usize).open_len() != 0 || self.board.pending(k as usize))
    }

    /// 受け箱に動くはずの知らせを持つ最初のworkerと、その中に`Joined`の知らせがあるか。知らせがそのworkerの最後の
    /// 取り出しの前に届いたか後に届いたかは問わない。各受け箱は、登録表の下で、その欄の区間で読む。
    pub(crate) fn inbox_left(&self) -> Option<(u32, bool)> {
        let mut registry = rank::registry(&self.shared);
        (0..self.workers()).find_map(|k| {
            let state = self.state(k as usize);
            let mut left = state
                .notices()
                .iter()
                .filter(|notice| runs(notice, &mut registry, k))
                .peekable();
            left.peek()?;
            Some((
                k,
                left.any(|notice| matches!(notice, Notice::Joined { .. })),
            ))
        })
    }

    /// worker `k`の止める語に止めるビットがあるか、`k`が止まりを記録した。
    fn stopping(&self, k: usize) -> bool {
        self.control.worker_bits(k) & STOP_BITS != 0 || self.stopped(k as u32)
    }

    fn state(&self, k: usize) -> Held<'_, Kernel<Notice, Job>> {
        self.slots[k].state.hold()
    }

    /// worker `k`の受け箱に知らせがある。
    pub(crate) fn has_notices(&self, k: u32) -> bool {
        !self.state(k as usize).notices().is_empty()
    }

    /// worker `k`の受け箱の知らせを、届いた順にすべて取る。forkを残したworkerの受け箱は取らず、カーネルが断る
    /// (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub(crate) fn take_notices(&self, k: u32) -> Result<Vec<Notice>, RunFault> {
        self.state(k as usize)
            .take_notices()
            .ok_or(RunFault::Internal(
                "a worker takes its notices with a fork pending",
            ))
    }

    /// worker `from`からworker `k`へ知らせを送る。積むことと起こしの決定は、相手の欄の1つの区間で行う。相手が眠った形
    /// なら、`woken`を立て、形を終えて`running`に数える。`NOTICE`と条件変数を鳴らすのは区間の後である
    /// (docs/spec/scheduler.mdの「眠りと起こし」)。
    fn send(&self, from: u32, k: u32, notice: Notice) {
        let Some(slot) = self.slots.get(k as usize) else {
            self.record(
                from,
                Cause::Fault(RunFault::Internal(
                    "a notice is sent to a worker the run does not have",
                )),
            );
            return;
        };
        let ring = slot.state.hold().send(notice);
        self.control.notice(k as usize);
        self.ring_after(k as usize, ring);
    }

    /// 取られた右の子の値を、`Notice::Joined`として親のworker `k`に送る。カーネルは、`from`がその子の仕事を持つことを
    /// 同じ区間で確かめ、`from`はもう何も持たない (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub(crate) fn joined(&self, from: u32, k: u32, serial: u64, value: Moved) {
        let Some(slot) = self.slots.get(k as usize) else {
            self.record(
                from,
                Cause::Fault(RunFault::Internal(
                    "a joined value is sent to a worker the run does not have",
                )),
            );
            return;
        };
        let sent = slot
            .state
            .hold()
            .send_joined(from as usize, Notice::Joined { serial, value });
        let Some(ring) = sent else {
            self.record(
                from,
                Cause::Fault(RunFault::Internal(
                    "a worker sends the value of a join job it does not hold",
                )),
            );
            return;
        };
        self.control.notice(k as usize);
        self.ring_after(k as usize, ring);
    }

    /// worker `t`の欄の区間の後。眠った形から出したworkerは`ring`と同じく鳴らし、joinで待つworkerはその欄の条件変数だけ
    /// を鳴らす。それが待つのは`Park`ではなくそこだからである。
    fn ring_after(&self, t: usize, ring: Ring) {
        match ring {
            Ring::Sleeper => self.ring(t),
            Ring::Joiner => self.slots[t].ring.notify_all(),
            Ring::Quiet => {}
        }
    }

    /// メインのworkerの眠った形を終える起こしと同じく、メインのworkerを鳴らす。
    pub(crate) fn ring_main(&self) {
        if let Some(k) = self.main {
            self.ring(k as usize);
        }
    }

    /// 区間が眠った形を終えた後に、worker `t`を鳴らす。その欄の条件変数、メインのworkerではその`Park`のwaker、driverを
    /// 持つworkerではそのdriverのwakerである。wakerはrunのlockを取らず、塞がないので、登録表の下で鳴らしてよい
    /// (docs/spec/scheduler.mdの「メインのworkerの待ち」「I/Oの受け持ち」)。どちらのwakerも自分のcatchの下で鳴らし、
    /// panicは`t`に記録する。`Park`のものは`RunFault::Park`、driverのものは`RunFault::Driver`である。鳴らしたworkerは
    /// そのまま進む。記録は起こしではない。記録が取るのは止まりの記録の順位2のlockだけで、`ring`を呼ぶ所はここで順位2の
    /// lockを持たず、driverのwakerはlockなしの欄から読む。
    fn ring(&self, t: usize) {
        self.slots[t].ring.notify_all();
        if self.main == Some(t as u32)
            && let Some(waker) = &self.main_waker
            && !rung(|| waker.wake())
        {
            self.record(
                t as u32,
                Cause::Fault(RunFault::Park("the park's waker panicked".to_string())),
            );
        }
        if let Some(waker) = self.slots[t].waker.get()
            && !rung(|| waker.wake())
        {
            self.record(
                t as u32,
                Cause::Fault(RunFault::Driver("the driver's waker panicked".to_string())),
            );
        }
    }

    /// worker `t`を起こす。相手の欄の1つの区間で`woken`を立て、相手が眠った形なら形を終えて`running`に数える。
    pub(crate) fn wake(&self, t: u32) {
        let ring = self.state(t as usize).wake();
        self.ring_after(t as usize, ring);
    }

    /// worker `k`の`WakeZero`。`wake`と同じようにworker 0を起こし、worker 0の欄の同じ区間で`owed`を下げる。次の効果を
    /// 返す。
    pub(crate) fn wake_zero(&self, k: u32) -> Result<IdleEffect, RunFault> {
        let woke = self.state(0).wake_zero(k as usize);
        let (ring, next) = woke.ok_or(RunFault::Internal("a wake of worker 0 nobody owes"))?;
        self.ring_after(0, ring);
        Ok(next)
    }

    /// `wait_join`の最初の区間。worker `k`の欄の1つの区間で、通し番号`serial`の`Joined`が受け箱にあれば取ってその値を、
    /// なければ`NOTICE`のほかの止めるビットの止まりを返す。どちらもなければ`None`で、何も変えない (
    /// docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub(crate) fn join_try(
        &self,
        k: u32,
        serial: u64,
        signs: &Signs,
    ) -> Option<Result<Moved, Stop>> {
        let mut state = self.state(k as usize);
        let found = self.join_found(&mut state, k, serial, signs);
        drop(state);
        found.map(|found| self.join_out(k, found))
    }

    /// `join_found`の答えをjoinの答えにする。知らせの読み違いは、欄のlockを放した後で記録する。
    fn join_out(&self, k: u32, found: Found) -> Result<Moved, Stop> {
        match found {
            Found::Value(value) => Ok(value),
            Found::Stop(stop) => Err(stop),
            Found::Misread => {
                self.record(
                    k,
                    Cause::Fault(RunFault::Internal(
                        "a join takes a notice that is not the joined value of its job",
                    )),
                );
                Err(Stop::Ended)
            }
        }
    }

    /// 区間の中で、`serial`の`Joined`か止まりを読む。見つけた出口は`joining`を下ろし、`Phase::Run`を書く。
    fn join_found(
        &self,
        state: &mut Held<'_, Kernel<Notice, Job>>,
        k: u32,
        serial: u64,
        signs: &Signs,
    ) -> Option<Found> {
        let own = state
            .notices()
            .iter()
            .position(|notice| matches!(notice, Notice::Joined { serial: s, .. } if *s == serial));
        if let Some(at) = own {
            signs.set_phase(k, Phase::Run);
            // カーネルは、受け箱のその知らせが、その通し番号の仕事を取ったworkerの送った`Joined`であることを
            // 確かめる (docs/spec/scheduler.mdの「`par`のforkとjoin」)
            let Some(Notice::Joined { value, .. }) = state.join_take(at, serial) else {
                state.join_stop();
                return Some(Found::Misread);
            };
            return Some(Found::Value(value));
        }
        if let Some(stop) = stop_of(self.control.worker_bits(k as usize)) {
            state.join_stop();
            signs.set_phase(k, Phase::Run);
            return Some(Found::Stop(stop));
        }
        None
    }

    /// 居残りの後の`wait_join`の待ち。worker `k`の欄の区間で行う。各区間は`join_found`と同じく読み、どちらでもなければ
    /// workerにjoinで待つ印を付け、`Phase::Join`を書いて条件変数で待つ。lockを放すのはその待ちだけである。待ちを出る区
    /// 間は印を下ろし、`Phase::Run`を書く。欄が終わっていれば待たず、止める語を読み直してその止まりかENDを返し、何も記録
    /// しない。ほかの知らせと`woken`はそのままで、workerは`running`に数えられたままである。`join_waits`は、条件変数で
    /// 待った呼び出しを1回だけ数える (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub(crate) fn join_wait(&self, k: u32, serial: u64, signs: &Signs) -> Result<Moved, Stop> {
        let mut state = self.state(k as usize);
        let mut blocked = false;
        loop {
            if let Some(found) = self.join_found(&mut state, k, serial, signs) {
                drop(state);
                return self.join_out(k, found);
            }
            match state.join_begin(serial) {
                Join::Waiting => {
                    if !blocked {
                        blocked = true;
                        self.join_waits.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Join::Ended => {
                    state.join_stop();
                    signs.set_phase(k, Phase::Run);
                    // 上で読んだ後に止めるビットが立ったかもしれない。読み直して、順に最初のビットで止まりを名指す
                    let stop = stop_of(self.control.worker_bits(k as usize));
                    return Err(stop.unwrap_or(Stop::Ended));
                }
                Join::Misuse => {
                    // 2回目からの断りでは前の回で立てた`joining`が残るので、ほかの出口と同じく下ろしてから出る
                    state.join_stop();
                    drop(state);
                    self.record(
                        k,
                        Cause::Fault(RunFault::Internal(
                            "a worker waits at a join while asleep, after it left or for a job nobody holds",
                        )),
                    );
                    signs.set_phase(k, Phase::Run);
                    return Err(Stop::Ended);
                }
            }
            signs.set_phase(k, Phase::Join);
            state.wait(&self.slots[k as usize].ring);
        }
    }

    /// joinの居残り。自分の止める語を、lockを取らずに最大`LINGER / PACE`回読み、0の読みの後に`PACE`回のpauseを置く。
    /// `Joined`を送る側は、その知らせを受け箱に入れた区間の後で`NOTICE`を立てる。答えは0でない語を読んだかである (
    /// docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub(crate) fn linger_join(&self, k: u32) -> bool {
        linger(|| self.control.worker_bits(k as usize) != 0)
    }

    /// 探す側の居残りが待つもの。自分の止める語が0でないか、ほかのworkerのdeckか開いた一覧に取れる仕事がある。どちらの
    /// 読みもlockを取らず、何も決めない (docs/spec/scheduler.mdの「眠りと起こし」)。
    pub(crate) fn work_shown(&self, k: u32) -> bool {
        self.control.worker_bits(k as usize) != 0
            || (0..self.workers()).any(|j| j != k && self.board.shows_work(j as usize))
    }

    pub(crate) fn join_waits(&self) -> u64 {
        self.join_waits.load(Ordering::Relaxed)
    }

    /// workerの方針が項の順を変えた。
    pub(crate) fn reordered(&self) {
        self.reorders.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn reorders(&self) -> u64 {
        self.reorders.load(Ordering::Relaxed)
    }

    /// runのすべてのworkerを起こす。止めるビットを立てた後に呼ぶので、眠った形のworkerはどれも起きて止まりを読む。
    pub(crate) fn wake_all(&self) {
        for t in 0..self.workers() {
            self.wake(t);
        }
    }

    /// `Park`。worker `k`の欄の1つの区間で、受け箱、`woken`、止まりを読み直す。どれかがあれば`woken`を下ろして戻る。
    /// どれも静かなら眠った形になり、`running`から抜ける。`owed`との順はカーネルが守る (docs/spec/scheduler.mdの「眠り
    /// と起こし」)。
    pub(crate) fn park(&self, k: u32) -> Result<Parked, RunFault> {
        let parked = {
            let mut state = self.state(k as usize);
            let stopping = self.stopping(k as usize);
            state.park(stopping)
        };
        match parked {
            Answer::Awake { other, next } => Ok(Parked::Awake { other, next }),
            Answer::Slept { next } => Ok(Parked::Slept { next }),
            Answer::Zero { next } => Ok(Parked::Zero { next }),
            Answer::Listed => Err(RunFault::Internal("a taker parks with a job listed")),
            Answer::Holding => Err(RunFault::Internal("a worker parks holding a join job")),
            Answer::Misuse => Err(RunFault::Internal("a worker parks out of its turn")),
        }
    }

    /// worker 0のほかのworkerの`Sleep`。眠った形が終わるまで欄の条件変数で待ち、同じ区間で`woken`を下ろして、受け箱に
    /// 知らせがあるか止まりがあるかと、次の効果を返す。
    pub(crate) fn sleep(&self, k: u32) -> Result<(bool, IdleEffect), RunFault> {
        let k = k as usize;
        let mut state = self.state(k);
        loop {
            let stopping = self.stopping(k);
            match state.sleep_exit(stopping) {
                Exit::Asleep => state.wait(&self.slots[k].ring),
                Exit::Woke { other, next } => return Ok((other, next)),
                Exit::Misuse => {
                    return Err(RunFault::Internal("a worker ends a sleep it is not in"));
                }
            }
        }
    }

    /// driverの待ちが戻った後の、worker `k`の欄の区間。まだ眠った形なら、待ちは自分で戻ったので、形を終えて`running`に
    /// 数える。`woken`を下ろし、待ちが自分で戻ったか、受け箱に知らせがあるか、止まりがあるかと、次の効果を返す。worker 0
    /// は判定の中にいて、次の効果は`Sleep`のままである (docs/spec/scheduler.mdの「眠りと起こし」)。
    pub(crate) fn woke(&self, k: u32) -> Result<(bool, IdleEffect), RunFault> {
        let mut state = self.state(k as usize);
        let stopping = self.stopping(k as usize);
        match state.woke(stopping) {
            Exit::Woke { other, next } => Ok((other, next)),
            Exit::Asleep | Exit::Misuse => Err(RunFault::Internal(
                "a driver wait returns to a worker not asleep in it",
            )),
        }
    }

    /// 判定の`Wait`と、driverのない`WaitUntil`。worker 0の眠った形が終わるまで欄の条件変数で待ち、判定の次の効果を返す。
    pub(crate) fn rest(&self) -> Result<VerdictEffect, RunFault> {
        let mut state = self.state(0);
        loop {
            match state.rest() {
                Rest::Asleep => state.wait(&self.slots[0].ring),
                Rest::Woke(next) => return Ok(next),
                Rest::Misuse => {
                    return Err(RunFault::Internal("the verdict waits outside a wait"));
                }
            }
        }
    }

    /// メインのworker `k`が、`Park`が戻った後か`Pending::run`を呼んだ後に、眠りが終わったかを読む区間。何かが起こした
    /// か、受け箱に知らせがあるか、止まりの途中か、`ready` (準備のできた列が空でないか、driverに出した操作がある) なら、
    /// 眠った形にまだあれば形を終えて自分を`running`に数え、`woken`を下ろし、次の効果を返す。そうでなければ眠りのままで
    /// ある。仮想の時計では、次の効果は時計の門である。もう眠りを終えたメインのworkerには、何も変えずに`Awake`と答える
    /// (docs/spec/scheduler.mdの「メインのworkerの待ち」「時計」)。
    pub(crate) fn rise(&self, k: u32, ready: bool) -> Result<Risen, RunFault> {
        let mut state = self.state(k as usize);
        let stopping = self.stopping(k as usize);
        match state.rise(ready || stopping) {
            Rise::Rose(next) => Ok(Risen::Rose(next)),
            Rise::Asleep => Ok(Risen::Asleep),
            Rise::Awake => Ok(Risen::Awake),
            Rise::Misuse => Err(RunFault::Internal(
                "a rise of a worker that is not the parked main worker",
            )),
        }
    }

    /// driverを持たないメインのworker `k`の`Park`の待ち。眠った形が終わるまで欄の条件変数で待つ。位置は変えず、眠りを
    /// 終えるのは待ちの後の`rise`である (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
    pub(crate) fn wait(&self, k: u32) {
        let k = k as usize;
        let mut state = self.state(k);
        while state.sleeps() {
            state.wait(&self.slots[k].ring);
        }
    }

    /// 判定の`Advance`が時計を進める前の、worker 0の欄の区間。起こしや知らせ、メインのworkerの`rise`は判定の`Count`と
    /// `Own`の後にもworkerを数えるので、ここで`running`を読み直す。どれかのworkerが数えられていれば偽を返し、時計は進
    /// まない。そうでなければ同じ区間で`advancing`を立て、`free`まで、眠りを終えたほかのworkerを時計の門で止める。席に
    /// よらず同じである (docs/spec/scheduler.mdの「判定」「時計」)。
    pub(crate) fn hold(&self) -> Result<bool, RunFault> {
        let held = self.state(0).hold();
        held.ok_or(RunFault::Internal("the clock is held outside an advance"))
    }

    /// `hold`の止めを終え、時計の門で待つworkerを進める。判定は`Advance`のどの出口でも、集めて期限の来た持ち主を起こし
    /// た後にこれを呼ぶ。worker 0自身もこの条件変数で眠るので、鳴らすのは`notify_all`である。
    pub(crate) fn free(&self) {
        let held = self.state(0).free();
        if held {
            self.slots[0].ring.notify_all();
        }
    }

    /// 時計の門。worker 0が仮想の時計を持つ間 (`hold`から`free`まで)、眠りを終えたworker `k`はループに戻る前にここで
    /// worker 0の欄の条件変数を待つ。待つ間は何も動かさず、何も集めない (docs/spec/scheduler.mdの「時計」)。次の効果を
    /// 返す。
    pub(crate) fn pass(&self, k: u32) -> Result<IdleEffect, RunFault> {
        let mut state = self.state(0);
        loop {
            match state.pass(k as usize) {
                Gate::Held => state.wait(&self.slots[0].ring),
                Gate::Passed(next) => return Ok(next),
                Gate::Misuse => {
                    return Err(RunFault::Internal(
                        "a worker passes the clock gate out of its turn",
                    ));
                }
            }
        }
    }

    /// 判定を終える区間。終える効果 (`Restart`、`RootClosed`、`Stop`、`Deadlock`) のどれでも、worker 0がまだ眠った形なら
    /// 形を終えて`running`に数え、`woken`を下ろす。worker 0の空きの手順の次の効果を返す (docs/spec/scheduler.mdの「判定」)。
    pub(crate) fn end(&self) -> Result<IdleEffect, RunFault> {
        let ended = self.state(0).end();
        ended.ok_or(RunFault::Internal("the verdict ends outside a verdict"))
    }

    /// ループを出たworker `k`を`running`から抜く。先にすべての欄を順に、それぞれの欄の区間で終え (カーネルの`close`)、
    /// 答えの鳴らすものを区間の後に鳴らす。この繰り返しに条件はなく、どの出口でも同じである。カーネルが`Left`と答える
    /// のは、すべての欄が終わった (`swept`が欄の数に達した) 後の`Work`のworkerだけである。手順の中のworkerは
    /// `Stranded`で、その位置に留まるが、もう誰も眠った形にならずjoinでも待たない。`Left`のほかの答えは内部の誤りとして
    /// 返す (docs/spec/scheduler.mdの「眠りと起こし」)。
    pub(crate) fn leave(&self, k: u32) -> Result<(), RunFault> {
        for t in 0..self.workers() as usize {
            let ring = self.state(t).close();
            self.ring_after(t, ring);
        }
        match self.state(k as usize).leave() {
            Leave::Left => Ok(()),
            Leave::Stranded | Leave::Misuse => {
                Err(RunFault::Internal("a worker leaves from inside a step"))
            }
            Leave::Unswept => Err(RunFault::Internal(
                "a worker leaves before every slot is ended",
            )),
        }
    }

    /// 判定の`Count`。眠った形にないworkerがあるかを読み、判定の次の効果を返す。
    pub(crate) fn running(&self) -> Result<VerdictEffect, RunFault> {
        self.board
            .count()
            .ok_or(RunFault::Internal("the verdict counts outside a verdict"))
    }

    /// 判定の`Lists`。どれかの欄の一覧に仕事があるかを読み、判定の次の効果を返す。各欄の長さはlockなしで読み、判定は
    /// `running`を読んだ後にだけこれを呼ぶ (docs/spec/scheduler.mdの「判定」)。
    pub(crate) fn any_listed(&self) -> Result<VerdictEffect, RunFault> {
        self.board.lists().ok_or(RunFault::Internal(
            "the verdict reads the lists outside a verdict",
        ))
    }

    /// 判定の`Registry`。シェルが登録表の区間で読んだもの`read`をカーネルに渡し、判定の次の効果を返す。
    pub(crate) fn registry(&self, read: Registered) -> Result<VerdictEffect, RunFault> {
        self.board.registry(read).ok_or(RunFault::Internal(
            "the verdict reads the registry outside a verdict",
        ))
    }

    /// 判定の`WaitUntil`か`Advance`の、driverの待ちの後の手順。`stalled`はdriverが何も進められないと答えたかである。
    /// 判定の次の効果を返す。
    pub(crate) fn after_wait(&self, stalled: bool) -> Result<VerdictEffect, RunFault> {
        self.board
            .after_wait(stalled)
            .ok_or(RunFault::Internal("the verdict ends a wait it is not in"))
    }

    /// 判定の`Own`。worker 0の欄の1つの区間で、カーネルが`running`、`owed`、`holds`をこの順に読み、欄を読む。シェルは
    /// 同じ区間でmail、`NOTICE`、止まりを読み、2つ目の呼び出しに渡す。それが判定の次の効果を決める。
    pub(crate) fn own(&self) -> Result<VerdictEffect, RunFault> {
        let misuse = || RunFault::Internal("the verdict reads its own facts outside a verdict");
        let mut state = self.state(0);
        state.own_counts().ok_or_else(misuse)?;
        let mail = self.shared.mail.pending();
        let notice = self.control.worker_bits(0) & Control::NOTICE != 0;
        let stop = self.stopping(0);
        state.own_facts(mail, notice, stop).ok_or_else(misuse)
    }

    /// `holds`を`on`にし、前の値を返す。下ろすときは、立っていたならworker 0の欄の同じ区間でworker 0を起こす
    /// (docs/spec/scheduler.mdの「ゲート」)。
    pub(crate) fn swap_holds(&self, on: bool) -> bool {
        let before = if on {
            self.board.raise_holds()
        } else {
            let lowered = self.state(0).lower_holds();
            match lowered {
                Some((before, ring)) => {
                    self.ring_after(0, ring);
                    before
                }
                None => false,
            }
        };
        match (before, on) {
            (false, true) => self.holds_raised.fetch_add(1, Ordering::Relaxed),
            (true, false) => self.holds_lowered.fetch_add(1, Ordering::Relaxed),
            _ => 0,
        };
        before
    }

    /// `holds`を立てた数と下ろした数。
    pub(crate) fn holds_edges(&self) -> (u64, u64) {
        (
            self.holds_raised.load(Ordering::Relaxed),
            self.holds_lowered.load(Ordering::Relaxed),
        )
    }

    pub(crate) fn holds(&self) -> bool {
        self.board.holds()
    }

    /// 分かれた席のrunでの、メインのworkerの欄。
    pub(crate) fn main_worker(&self) -> Option<u32> {
        self.main
    }

    /// 今始めるタスクを持つworker。固定したタスクはメインのworkerに行き、それは合わせた席のrunではworker 0である。ほか
    /// のタスクはworker 1..N-1に順番に行き、runにほかのworkerがなければworker 0に行く。メインのworkerには行かない
    /// (docs/spec/scheduler.mdの「メインのworker」)。
    pub(crate) fn next_owner(&self, pinned: bool) -> u32 {
        if pinned {
            return self.main.unwrap_or(0);
        }
        let peers = self.main.unwrap_or(self.workers()) as u64;
        match peers {
            0 | 1 => 0,
            _ => 1 + (self.next_place.fetch_add(1, Ordering::Relaxed) % (peers - 1)) as u32,
        }
    }

    /// worker `k`が、項と項の間でほかの一覧から取るか空きの手順に入る前に、`Roam`に移る。まだjoinしていないforkがあるか、
    /// forkを負っているか、ほかのworkerの仕事を持てば、カーネルが断る (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub(crate) fn roam(&self, k: u32) -> Result<(), RunFault> {
        if self.state(k as usize).roam() {
            Ok(())
        } else {
            Err(RunFault::Internal(
                "a worker roams with a fork pending or a job held",
            ))
        }
    }

    /// 何も取らなかった`Foreign`の後、worker `k`を`Roam`から`Work`に戻す。
    pub(crate) fn unroam(&self, k: u32) -> Result<(), RunFault> {
        if self.board.unroam(k as usize) {
            Ok(())
        } else {
            Err(RunFault::Internal(
                "a worker returns from a roam it is not in",
            ))
        }
    }

    /// worker `k`の`IncSleepers`。空きの手順の入口`Idle`の最初の効果でもある。次の効果を返す。
    pub(crate) fn raise_sleepers(&self, k: u32) -> Result<IdleEffect, RunFault> {
        counted(self.board.raise_sleepers(k as usize))
    }

    /// worker `k`の`DecSleepers`。次の効果を返す。
    pub(crate) fn lower_sleepers(&self, k: u32) -> Result<IdleEffect, RunFault> {
        counted(self.board.lower_sleepers(k as usize))
    }

    /// worker `k`の`IncSearching`。次の効果を返す。
    pub(crate) fn raise_searching(&self, k: u32) -> Result<IdleEffect, RunFault> {
        counted(self.board.raise_searching(k as usize))
    }

    /// worker `k`の`DecSearching`。次の効果を返す。
    pub(crate) fn lower_searching(&self, k: u32) -> Result<IdleEffect, RunFault> {
        counted(self.board.lower_searching(k as usize))
    }

    /// worker `k`の`Enlist`。眠りの集合の区間である。次の効果を返す。
    pub(crate) fn enlist(&self, k: u32) -> Result<IdleEffect, RunFault> {
        let enlisted = self.set.hold().enlist(k as usize);
        enlisted.ok_or(RunFault::Internal("a worker enlists out of its turn"))
    }

    /// worker `k`の`Delist`。眠りの集合の区間で、`k`がまだ集合にいたかをカーネルが読み、`other` (ループにすることがある)
    /// と合わせて次の効果を決める。
    pub(crate) fn delist(&self, k: u32, other: bool) -> Result<IdleEffect, RunFault> {
        let delisted = self.set.hold().delist(k as usize, other);
        delisted.ok_or(RunFault::Internal("a worker delists out of its turn"))
    }

    /// worker `k`の`PassOn`。眠りの集合の区間で、載ったworkerを1つ取り出す。次の効果と取り出したworkerを返し、`k`は次の
    /// 効果`Wake`でそのworkerを起こす (`carry_wake`)。
    pub(crate) fn pass_on(&self, k: u32) -> Result<(IdleEffect, Option<u32>), RunFault> {
        let popped = self.set.hold().pass_on(k as usize);
        popped.ok_or(RunFault::Internal(
            "a worker passes a wake on out of its turn",
        ))
    }

    /// worker `k`の`Wake`。`PassOn`が取り出したworker `t`を、その欄の1つの区間で起こす。次の効果を返す。
    pub(crate) fn carry_wake(&self, k: u32, t: u32) -> Result<IdleEffect, RunFault> {
        let misuse = || RunFault::Internal("a worker wakes a worker it did not take out");
        let slot = self.slots.get(t as usize).ok_or_else(misuse)?;
        let woke = slot.state.hold().carry_wake(k as usize);
        let (ring, next) = woke.ok_or_else(misuse)?;
        self.ring_after(t as usize, ring);
        Ok(next)
    }

    /// worker `k`の`Push`。自分の欄の1つの区間でセルの仕事を積んで`listed`を書き、眠ったworkerがいて探すworkerがいない
    /// かを1回の読みで読む (docs/spec/scheduler.mdの「仕事の一覧」)。仕事の通し番号と次の効果を返す。
    #[inline]
    pub(crate) fn push(&self, k: u32, job: Job) -> Result<(u64, IdleEffect), RunFault> {
        let published = self.state(k as usize).publish(job);
        match published {
            Published::Pushed { serial, next } => Ok((serial, next)),
            Published::Full => Err(RunFault::Internal("an open list ran out of serials")),
            Published::Misuse => Err(RunFault::Internal("a worker publishes out of its turn")),
        }
    }

    /// worker `k`の走査が欄`from`を、その欄の1つの区間で訪れ、最も古いセルの仕事を、なければそのworkerのdeckの最も古い
    /// forkを取る (docs/spec/scheduler.mdの「仕事の一覧」)。
    pub(crate) fn scan_visit(&self, k: u32, from: u32) -> Result<Visited, RunFault> {
        let misuse = || RunFault::Internal("a worker scans out of its turn");
        let slot = self.slots.get(from as usize).ok_or_else(misuse)?;
        let visited = slot.state.hold().scan_visit(k as usize);
        match visited {
            Visit::Took {
                serial, job, next, ..
            } => Ok(Visited::Took { serial, job, next }),
            Visit::Empty => Ok(Visited::Empty),
            Visit::Raced => Ok(Visited::Raced),
            Visit::Misuse => Err(misuse()),
        }
    }

    /// 何も取らなかったworker `k`の走査を、ほかの欄をすべて訪れた後に終える。次の効果を返す。
    pub(crate) fn scan_end(&self, k: u32) -> Result<IdleEffect, RunFault> {
        self.board
            .scan_end(k as usize)
            .ok_or(RunFault::Internal("a worker ends a scan out of its turn"))
    }

    /// ループの`Detached`。worker `k`の自分の一覧の最も古いセルの仕事を、その欄の1つの区間で取る。
    pub(crate) fn take_detached(&self, k: u32) -> Option<Job> {
        self.state(k as usize).take_detached()
    }

    /// worker `k`の`Grow`。自分の欄の1つの区間で、deckに段を1つ足す。
    pub(crate) fn grow(&self, k: u32) -> Result<(), RunFault> {
        grown(self.state(k as usize).grow())
    }

    /// worker `k`のdeckに、載せたか取られて片付いていないforkがあるか。deckの語を1回読む。lockは取らない。
    pub(crate) fn pending(&self, k: u32) -> bool {
        self.board.pending(k as usize)
    }

    /// worker `k`の手。kitはまだ席にある。手はworker `k`の核が持ち、`Run`は持たない (docs/spec/scheduler.mdの「もの」)。
    pub(crate) fn hand(&self, k: u32) -> Hand<Job> {
        Board::hand(&self.board, k as usize)
    }

    /// runのworker。worker 0を含む。
    pub(crate) fn workers(&self) -> u32 {
        self.board.n() as u32
    }

    /// workerがほかのworkerの一覧から仕事を取った。
    pub(crate) fn claimed(&self) {
        self.claims.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn claims(&self) -> u64 {
        self.claims.load(Ordering::Relaxed)
    }
}

/// `waiting`を数える関数の答え。`None`は誤用である。
fn counted(next: Option<IdleEffect>) -> Result<IdleEffect, RunFault> {
    next.ok_or(RunFault::Internal("a worker counts itself out of its turn"))
}

/// `wake`を動かし、panicせずに戻ったかを返す。panicのpayloadは自分のcatchの下で落とし、その2度目のpanicのpayloadは
/// 忘れる。
fn rung(wake: impl FnOnce()) -> bool {
    match panic::catch_unwind(AssertUnwindSafe(wake)) {
        Ok(()) => true,
        Err(payload) => {
            if let Err(again) = panic::catch_unwind(AssertUnwindSafe(|| drop(payload))) {
                mem::forget(again);
            }
            false
        }
    }
}

/// `bits`の止めるビットの止まり。順は`eml_heap`のもの (`INTERRUPT`、`TERMINATE`、`MEMORY`、`END`) で、`NOTICE`は止まりで
/// はない。
fn stop_of(bits: u32) -> Option<Stop> {
    if bits & Control::INTERRUPT != 0 {
        Some(Stop::Interrupted)
    } else if bits & Control::TERMINATE != 0 {
        Some(Stop::Terminated)
    } else if bits & Control::MEMORY != 0 {
        Some(Stop::MemoryLimit)
    } else if bits & Control::END != 0 {
        Some(Stop::Ended)
    } else {
        None
    }
}

/// `Signs::current`の、項を動かしていない値。セルの番号の即値は、使い切ったgenerationを持たないので、これにならない。
pub const NO_CELL: u64 = u64::MAX;

/// 仕事が動く間の`Signs::current`の上半分。下半分は、仕事を取った一覧のworkerの番号である。セルの番号は使い切った世代を
/// 持たず、workerの番号は`u32::MAX`より小さいので、この値はセルの番号でも`NO_CELL`でもない。
pub const JOB_TAG: u64 = NO_CELL << 32;

/// workerが何をしているか (docs/spec/scheduler.mdの「フック」)。数はプロファイラの記録のファイルに入るので固定である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    /// 項かループを動かす。
    Run = 0,
    /// 空きのworkerのインタプリタを動かす。眠った形で待つ間も含む。worker 0では判定も含む。
    Idle = 1,
    /// joinで、取られた右の子の値を待つ。
    Join = 2,
    /// メインのworkerが`Park`で待つ。
    Park = 3,
}

impl Phase {
    /// 数で引く名前。記録のファイルを読む側がphaseを名前で出すのに使う。
    pub const NAMES: [&'static str; 4] = ["run", "idle", "join", "park"];
}

/// workerごとのフックの値。runの外でも読めるように、自分の`Arc`に置く。読み手が届くのは、workerごとのアトミックな
/// 値だけで、ヒープの語には届かない。スケジューラのどの判断もこれを読まない。
pub struct Signs {
    signs: Box<[Sign]>,
}

struct Sign {
    current: AtomicU64,
    phase: AtomicU8,
    /// スタックの`base`と`top`。`top`が0の間は測っていない。`top`はスレッドのスタックポインタなので0にならない。
    base: AtomicUsize,
    top: AtomicUsize,
}

impl Signs {
    pub(crate) fn new(workers: usize) -> Signs {
        Signs {
            signs: (0..workers)
                .map(|_| Sign {
                    current: AtomicU64::new(NO_CELL),
                    phase: AtomicU8::new(Phase::Run as u8),
                    base: AtomicUsize::new(0),
                    top: AtomicUsize::new(0),
                })
                .collect(),
        }
    }

    /// worker `k`が動かしている項。タスクのセルの番号の即値か、仕事では`JOB_TAG`と仕事を取った一覧のworkerの番号の和、
    /// どちらでもなければ`NO_CELL`である。
    pub fn current(&self, k: u32) -> u64 {
        self.signs[k as usize].current.load(Ordering::Relaxed)
    }

    pub fn phase(&self, k: u32) -> Phase {
        // 数の取り決めを列挙体の側だけに置くため、リテラルでなく列挙体の数で照らす
        const RUN: u8 = Phase::Run as u8;
        const IDLE: u8 = Phase::Idle as u8;
        const JOIN: u8 = Phase::Join as u8;
        match self.signs[k as usize].phase.load(Ordering::Relaxed) {
            RUN => Phase::Run,
            IDLE => Phase::Idle,
            JOIN => Phase::Join,
            _ => Phase::Park,
        }
    }

    /// worker `k`のスタックの`(base, top)`。エンジンがまだ書いていなければ`None`である。
    pub fn stack(&self, k: u32) -> Option<(usize, usize)> {
        let sign = &self.signs[k as usize];
        // `top`を`Acquire`で読むので、0でなければ、同じ書き手が先に書いた`base`も見える
        let top = sign.top.load(Ordering::Acquire);
        (top != 0).then(|| (sign.base.load(Ordering::Relaxed), top))
    }

    pub(crate) fn set_current(&self, k: u32, current: u64) {
        self.signs[k as usize]
            .current
            .store(current, Ordering::Relaxed);
    }

    pub(crate) fn set_phase(&self, k: u32, phase: Phase) {
        self.signs[k as usize]
            .phase
            .store(phase as u8, Ordering::Relaxed);
    }

    pub(crate) fn set_stack(&self, k: u32, base: usize, top: usize) {
        let sign = &self.signs[k as usize];
        sign.base.store(base, Ordering::Relaxed);
        sign.top.store(top, Ordering::Release);
    }
}

/// worker `from`の`Here`の宛先。`cells`は登録表を持ったまま、ほかのworkerに知らせを送るときにだけ呼ぶ。どのメソッドも
/// 順位1の印を付けるので、相手の欄のlockはその下の順位2のlockになる (docs/spec/scheduler.mdの「lockの順位」)。
pub(crate) struct Mailer {
    run: Arc<Run>,
    from: u32,
}

impl Mailer {
    pub(crate) fn new(run: Arc<Run>, from: u32) -> Mailer {
        Mailer { run, from }
    }

    fn notify(&self, k: u32, notice: Notice) {
        let _registry = rank::under_registry();
        self.run.send(self.from, k, notice);
    }
}

impl Post for Mailer {
    fn wake(&self, k: u32, w: Woken) {
        self.notify(k, Notice::Wake(w));
    }

    fn cancel(&self, k: u32, cell: CellRef) {
        self.notify(k, Notice::Cancel(cell));
    }

    fn place(&self, k: u32, cell: CellRef, worker: u32, closure: Word) {
        self.notify(
            k,
            Notice::Place {
                cell,
                worker,
                // SAFETY: `Post::place`を呼ぶのは`cells`の関数だけで (SM-7)、`Registry::start`は渡す前に`closure`を
                // タスクのID`worker`へ`share`した。知らせはその参照を1つ持つ (SM-6)。
                closure: unsafe { Marked::placed(closure) },
            },
        );
    }

    fn submit(&self, k: u32, op: CellRef) {
        self.notify(k, Notice::Submit(op));
    }

    fn cancel_io(&self, k: u32, op: CellRef) {
        self.notify(k, Notice::CancelIo(op));
    }

    fn completion(&self, k: u32, op: CellRef) {
        self.notify(k, Notice::Completion(op));
    }
}

/// 受け箱の知らせ`notice`をworker `k`が受け取れば、動くはずか。`Place`、`Joined`、`Completion`は動き、`Wake`は`k`の
/// タスクを再開するときに動く。`Submit`と`CancelIo`はhostで何も動かさず、その操作を待つタスクは登録表の確かめが見つける
/// (docs/spec/scheduler.mdの「runの終わり」)。
fn runs(notice: &Notice, registry: &mut Registry, k: u32) -> bool {
    match notice {
        Notice::Place { .. } | Notice::Joined { .. } | Notice::Completion(_) => true,
        Notice::Wake(w) => registry.would_run(w, k),
        Notice::Cancel(_) | Notice::Submit(_) | Notice::CancelIo(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use eml_heap::{Control, IoWaker, Limits};

    use eml_io::Clock;
    use eml_steps::hand::{Hand, Offer, Take};
    use eml_steps::idle::Effect as IdleEffect;
    use eml_steps::slot::{Grown, Leave};

    use super::{Cause, Parked, Run, Stopped, Visited, grown};
    use crate::cells::HostBin;
    use crate::driver::RunClock;
    use crate::error::RunFault;

    struct Panics;

    impl IoWaker for Panics {
        fn wake(&self) {
            panic!("the waker panics");
        }
    }

    #[derive(Default)]
    struct Counts(AtomicU32);

    impl IoWaker for Counts {
        fn wake(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn bin() -> Arc<HostBin> {
        Arc::new(HostBin::new(Arc::default(), false))
    }

    /// worker `k`が空きの手順を順に行い、何も見つけずにparkしたときの答え。
    fn park_in_turn(run: &Run, k: u32) -> Parked {
        let n = run.workers();
        run.roam(k).unwrap();
        let mut effect = run.raise_sleepers(k).unwrap();
        loop {
            effect = match effect {
                IdleEffect::Enlist => run.enlist(k).unwrap(),
                IdleEffect::Scan => {
                    for i in 1..n {
                        assert!(matches!(
                            run.scan_visit(k, (k + i) % n).unwrap(),
                            Visited::Empty
                        ));
                    }
                    run.scan_end(k).unwrap()
                }
                IdleEffect::Park => return run.park(k).unwrap(),
                other => panic!("{other:?}"),
            };
        }
    }

    fn quiet(parked: Parked) -> bool {
        matches!(parked, Parked::Slept { .. } | Parked::Zero { .. })
    }

    /// 眠った形を終えた起こしがdriverのwakerを鳴らし、それがpanicすると、鳴らしたスレッドはそのまま進み、wakerの
    /// workerに`RunFault::Driver`を記録する。2つのwakerを持つメインのworkerでは、`Park`のwakerがpanicしてもdriverの
    /// wakerは鳴る (docs/spec/scheduler.mdの「I/Oの受け持ち」)。driverを持つworkerが2つ以上あるrunは渡されたdriverを
    /// 持てないので、テストの書いたwakerを鳴らすのはこの単体テストである。
    #[test]
    fn a_driver_waker_that_panics_is_recorded() {
        let control = Arc::new(Control::new(Limits {
            workers: 1,
            ..Limits::default()
        }));
        let run = Run::separate(
            control,
            1,
            RunClock::start(Clock::real()),
            Some(Arc::new(Panics)),
        );
        let counts = Arc::new(Counts::default());
        run.publish(0, Arc::new(Panics), bin());
        run.publish(1, counts.clone(), bin());
        assert!(quiet(park_in_turn(&run, 0)));
        run.wake(0);
        assert_eq!(
            run.take_stop(),
            Some(Stopped {
                worker: 0,
                cause: Cause::Fault(RunFault::Driver("the driver's waker panicked".to_string())),
            })
        );
        assert!(run.stopped(0));
        assert!(quiet(run.park(1).unwrap()));
        run.wake(1);
        assert_eq!(counts.0.load(Ordering::SeqCst), 1);
        assert_eq!(
            run.take_stop(),
            Some(Stopped {
                worker: 1,
                cause: Cause::Fault(RunFault::Park("the park's waker panicked".to_string())),
            })
        );
    }

    /// カーネルが断った`roam`と`unroam`は、シェルでは内部の誤りである (docs/spec/scheduler.mdの「`par`のforkと
    /// join」)。
    #[test]
    fn a_refused_roam_is_internal() {
        let control = Arc::new(Control::new(Limits {
            workers: 2,
            ..Limits::default()
        }));
        let run = Run::separate(control, 2, RunClock::start(Clock::real()), None);
        run.roam(1).unwrap();
        assert_eq!(
            run.roam(1),
            Err(RunFault::Internal(
                "a worker roams with a fork pending or a job held"
            ))
        );
        run.unroam(1).unwrap();
        assert_eq!(
            run.unroam(1),
            Err(RunFault::Internal(
                "a worker returns from a roam it is not in"
            ))
        );
    }

    /// worker `k`の手で、即値を閉包に持つjoinの仕事をそのdeckに載せる。kitを席に戻した手と、forkの通し番号を返す。
    fn fork_on(run: &Run, k: u32) -> (Hand<crate::job::Job>, u64) {
        let mut hand = run.hand(k);
        let mut job = join_job();
        loop {
            assert!(hand.lift());
            let offered = hand.offer(job);
            hand.lay();
            match offered {
                Offer::Done { serial, .. } => return (hand, serial),
                Offer::Grow(back) => {
                    job = back;
                    run.grow(k).unwrap();
                }
                Offer::Misuse(_) => panic!("the fork is refused"),
            }
        }
    }

    /// 即値を閉包に持つjoinの仕事。
    fn join_job() -> crate::job::Job {
        use eml_heap::Word;

        use crate::cells::CellRef;
        use crate::job::{Done, Job, Marked};

        Job {
            // SAFETY: 即値は`share`なしにworkerの間を渡り、参照を持たないので、この`Marked`はSM-6が守るものを何も持たな
            // い。これはテストのコードで、保証の外である (docs/spec/lir.mdの「エンジンの約束」)。
            g: unsafe { Marked::shared(Word::UNIT) },
            id: 1,
            site: 0,
            done: Done::Cell(CellRef::decode(0)),
        }
    }

    /// 即値の、取られた右の子の値。
    fn unit_value() -> crate::job::Moved {
        use eml_heap::Word;

        // SAFETY: 即値は局所の物体に届かず、参照を持たないので、この`Moved`はSM-5とSM-6が守るものを何も持たない。これは
        // テストのコードで、保証の外である (docs/spec/lir.mdの「エンジンの約束」)。
        unsafe { crate::job::Moved::end(crate::job::End::Value(Word::UNIT)) }
    }

    /// worker `k`が空きの手順を順に行い、走査の訪問で欄`from`の最も古い仕事を取って`Work`に戻る。その通し番号を返す。
    fn take_in_turn(run: &Run, k: u32, from: u32) -> u64 {
        run.roam(k).unwrap();
        let mut effect = run.raise_sleepers(k).unwrap();
        let mut serial = None;
        let mut woken = None;
        loop {
            effect = match effect {
                IdleEffect::Enlist => run.enlist(k).unwrap(),
                IdleEffect::Scan => {
                    let Visited::Took {
                        serial: s, next, ..
                    } = run.scan_visit(k, from).unwrap()
                    else {
                        panic!("the visit takes nothing");
                    };
                    serial = Some(s);
                    next
                }
                IdleEffect::Delist => run.delist(k, true).unwrap(),
                IdleEffect::DecSleepers => run.lower_sleepers(k).unwrap(),
                IdleEffect::DecSearching => run.lower_searching(k).unwrap(),
                IdleEffect::PassOn => {
                    let (next, t) = run.pass_on(k).unwrap();
                    woken = t;
                    next
                }
                IdleEffect::Wake => run.carry_wake(k, woken.take().unwrap()).unwrap(),
                IdleEffect::Work => return serial.unwrap(),
                other => panic!("{other:?}"),
            };
        }
    }

    /// カーネルが断った`send_joined`を、シェルは送り手の内部の誤りとして記録する。ここでは送り手が受け手のjoinの仕事を
    /// 持たないので、カーネルが断る (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    #[test]
    fn a_refused_send_joined_is_internal() {
        let control = Arc::new(Control::new(Limits {
            workers: 2,
            ..Limits::default()
        }));
        let run = Run::new(control, 2, RunClock::start(Clock::real()));
        run.joined(1, 0, 1, unit_value());
        assert_eq!(
            run.take_stop(),
            Some(Stopped {
                worker: 1,
                cause: Cause::Fault(RunFault::Internal(
                    "a worker sends the value of a join job it does not hold"
                )),
            })
        );
        assert!(!run.has_notices(0));
    }

    /// カーネルが`Parked::Holding`と答えた`park`は、シェルでは内部の誤りである。ほかのworkerのjoinの仕事を持つworker
    /// は、その値を送るまで眠らない (docs/spec/scheduler.mdの「`par`のforkとjoin」)。`Work`から直に`Park`へ行けるの
    /// はメインのworkerだけなので、仕事を取るのはメインのworkerである。メインのworkerは本当のループでは一覧を走査しない
    /// ので、この形はシェルの写し方を固定するためだけに作る。
    #[test]
    fn a_park_holding_a_join_job_is_internal() {
        let control = Arc::new(Control::new(Limits {
            workers: 2,
            ..Limits::default()
        }));
        let run = Run::separate(control, 1, RunClock::start(Clock::real()), None);
        let (_hand, serial) = fork_on(&run, 0);
        assert_eq!(take_in_turn(&run, 1, 0), serial);
        assert!(matches!(
            run.park(1),
            Err(RunFault::Internal("a worker parks holding a join job"))
        ));
    }

    /// joinで待つworkerの受け箱を取る呼び出しをカーネルは断り、シェルはそれを内部の誤りとする。joinで待つworkerは、
    /// 取られたforkを負っている (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    #[test]
    fn a_refused_take_notices_is_internal() {
        use eml_steps::slot::Join;

        let control = Arc::new(Control::new(Limits {
            workers: 2,
            ..Limits::default()
        }));
        let run = Run::new(control, 2, RunClock::start(Clock::real()));
        let (mut hand, serial) = fork_on(&run, 0);
        assert_eq!(take_in_turn(&run, 1, 0), serial);
        assert!(hand.lift());
        assert!(matches!(hand.take(serial), Take::Stolen));
        hand.lay();
        assert!(matches!(run.state(0).join_begin(serial), Join::Waiting));
        assert!(matches!(
            run.take_notices(0),
            Err(RunFault::Internal(
                "a worker takes its notices with a fork pending"
            ))
        ));
    }

    /// 受け箱の`Notice::Joined`が、その通し番号の仕事を取ったworkerの送ったものでなければ、カーネルは`join_take`を断
    /// る。joinは待たずに止まり、シェルはそのworkerの内部の誤りを記録する (docs/spec/scheduler.mdの「`par`のforkと
    /// join」)。
    #[test]
    fn a_refused_join_take_is_internal() {
        use eml_heap::Stop;

        use super::{Notice, Signs};

        let control = Arc::new(Control::new(Limits {
            workers: 2,
            ..Limits::default()
        }));
        let run = Run::new(control, 2, RunClock::start(Clock::real()));
        let serial = 1;
        run.send(
            1,
            0,
            Notice::Joined {
                serial,
                value: unit_value(),
            },
        );
        let signs = Signs::new(2);
        assert!(matches!(run.join_wait(0, serial, &signs), Err(Stop::Ended)));
        assert_eq!(
            run.take_stop(),
            Some(Stopped {
                worker: 0,
                cause: Cause::Fault(RunFault::Internal(
                    "a join takes a notice that is not the joined value of its job"
                )),
            })
        );
    }

    /// 居残りは`PACE`回のpauseごとに1回読み、真を読んだその読みで戻り、読まなければ`LINGER / PACE`回で戻る (
    /// docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    #[test]
    fn a_linger_reads_until_it_sees_or_its_bound_passes() {
        use super::{LINGER, PACE, linger};

        let mut reads = 0;
        assert!(!linger(|| {
            reads += 1;
            false
        }));
        assert_eq!(reads, LINGER / PACE);
        let mut reads = 0;
        assert!(linger(|| {
            reads += 1;
            reads == 3
        }));
        assert_eq!(reads, 3);
    }

    /// joinの居残りは自分の止める語だけを読む。知らせは受けるworkerの語に`NOTICE`を立てるので、居残りはほかの
    /// workerへの知らせでは終わらず、自分への知らせか止めるビットで終わる (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    #[test]
    fn a_join_linger_ends_on_its_own_notice_or_stop() {
        use super::Notice;

        let control = Arc::new(Control::new(Limits {
            workers: 2,
            ..Limits::default()
        }));
        let run = Run::new(control.clone(), 2, RunClock::start(Clock::real()));
        assert!(!run.linger_join(0));
        run.send(
            0,
            1,
            Notice::Joined {
                serial: 1,
                value: unit_value(),
            },
        );
        assert!(!run.linger_join(0));
        assert!(run.linger_join(1));
        let control = Arc::new(Control::new(Limits {
            workers: 2,
            ..Limits::default()
        }));
        let run = Run::new(control.clone(), 2, RunClock::start(Clock::real()));
        control.interrupt();
        assert!(run.linger_join(0));
    }

    /// 探す側の居残りが待つものは、ほかのworkerのdeckの取れる段か、自分の止める語である。自分のdeckは数えない (
    /// docs/spec/scheduler.mdの「眠りと起こし」)。
    #[test]
    fn a_searcher_sees_another_deck_or_its_own_word() {
        use super::Notice;

        let control = Arc::new(Control::new(Limits {
            workers: 3,
            ..Limits::default()
        }));
        let run = Run::new(control, 3, RunClock::start(Clock::real()));
        assert!(!run.work_shown(1));
        let (_hand, _serial) = fork_on(&run, 0);
        assert!(run.work_shown(1));
        assert!(run.work_shown(2));
        assert!(!run.work_shown(0));
        run.send(
            0,
            0,
            Notice::Joined {
                serial: 1,
                value: unit_value(),
            },
        );
        assert!(run.work_shown(0));
    }

    /// カーネルが`leave`に`Left`と答えなかったworkerも、すべての欄を終えている。眠った形のworkerは起き、ほかの
    /// workerは`Work`から抜けられる (docs/spec/scheduler.mdの「眠りと起こし」)。
    #[test]
    fn a_stranded_leave_still_ends_every_slot() {
        let control = Arc::new(Control::new(Limits {
            workers: 3,
            ..Limits::default()
        }));
        let run = Run::separate(control, 2, RunClock::start(Clock::real()), None);
        assert!(matches!(run.park(2).unwrap(), Parked::Slept { .. }));
        assert!(run.state(2).sleeps());
        // worker 1は`Roam`にいる。それでもすべての欄を終え、その`leave`には`Stranded`が返る
        run.roam(1).unwrap();
        assert_eq!(
            run.leave(1),
            Err(RunFault::Internal("a worker leaves from inside a step"))
        );
        assert!(!run.state(2).sleeps());
        // worker 1の繰り返しだけで`swept`は欄の数に達しているので、`Work`のworker 0は自分で欄を終えなくても`Left`を受け取る
        assert_eq!(run.state(0).leave(), Leave::Left);
    }

    /// 欄が終わった後にjoinで待とうとするworkerは待たない。止めるビットが何であってもカーネルは欄が終わったと答え、
    /// 何も記録しない (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    #[test]
    fn a_join_at_an_ended_slot_stops() {
        use eml_heap::Stop;

        use super::Signs;

        let control = Arc::new(Control::new(Limits {
            workers: 3,
            ..Limits::default()
        }));
        let run = Run::separate(control, 2, RunClock::start(Clock::real()), None);
        let (mut hand, serial) = fork_on(&run, 0);
        // worker 1が走査の訪問でjoinの仕事を取る
        run.roam(1).unwrap();
        let mut effect = run.raise_sleepers(1).unwrap();
        let taken = loop {
            effect = match effect {
                IdleEffect::Enlist => run.enlist(1).unwrap(),
                IdleEffect::Scan => break run.scan_visit(1, 0).unwrap(),
                other => panic!("{other:?}"),
            };
        };
        assert!(matches!(taken, Visited::Took { serial: s, .. } if s == serial));
        assert!(hand.lift());
        assert!(matches!(hand.take(serial), Take::Stolen));
        hand.lay();
        // worker 2がすべての欄を終える。止めるビットは立てない
        assert_eq!(run.leave(2), Ok(()));
        let signs = Signs::new(3);
        assert!(matches!(run.join_wait(0, serial, &signs), Err(Stop::Ended)));
        assert_eq!(run.take_stop(), None);
    }

    /// 静止で仕事を待てる残りは、runの最初の静止が決めた1つの期限から測る。後の静止はその期限までの残りを受け取り、
    /// 期限の後では0を受け取る (docs/spec/scheduler.mdの「runの終わり」)。
    #[test]
    fn every_quiescence_wait_shares_one_job_deadline() {
        use std::time::Duration;

        let control = Arc::new(Control::new(Limits::default()));
        let run = Run::new(control, 2, RunClock::start(Clock::virtual_time()))
            .with_io(None, Duration::from_secs(1));
        let ms = Duration::from_millis;
        assert_eq!(run.job_wait(ms(10)), ms(1000));
        assert_eq!(run.job_wait(ms(400)), ms(610));
        assert_eq!(run.job_wait(ms(2000)), Duration::ZERO);
    }

    /// 段の数が上限に達したというカーネルの答え`Full`は、どのビルドでも内部の誤りである。`grow`の誤用の答えは、別の
    /// 内部の誤りである。2^30段のdeckは作れないので、シェルの写し方 (`grown`) をカーネルの答えの値に当てて確かめる
    /// (docs/spec/scheduler.mdの「仕事の一覧」)。
    #[test]
    fn a_fork_past_the_last_level_is_an_internal_error() {
        assert_eq!(grown(Grown::Grown), Ok(()));
        assert_eq!(
            grown(Grown::Full),
            Err(RunFault::Internal("a deck ran out of levels"))
        );
        assert_eq!(
            grown(Grown::Misuse),
            Err(RunFault::Internal("a worker forks out of its turn"))
        );
    }
}
