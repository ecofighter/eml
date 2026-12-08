//! 1つのrunのworkerが分け合う状態 (docs/spec/scheduler.mdの「もの」「runの手順」「眠りと起こし」)。1つのrunの間だけ
//! ある。

use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, OnceLock};
use std::time::Duration;

use eml_heap::{Control, IoWaker, Stop, Word};
use eml_steps::open::Open;
use eml_steps::sleepers::Sleepers;

use crate::cells::{CellRef, HostBin, Post, Registry, Shared, Woken};
use crate::config::Seat;
use crate::driver::{JOB_QUIESCE_LIMIT, RunClock};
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
    slots: Box<[Slot]>,
    // 空きの手順の4つの数。カーネルのモデルは逐次一貫性を前提にするので、どのアクセスも`SeqCst`である (docs/spec/schedu
    // ler.mdの「信頼の一覧」のST-2)
    /// 眠った形にないworkerの数。
    running: AtomicUsize,
    /// 上の32ビットが`sleepers`、下の32ビットが`searching`である。カーネルのモデルは2つを1つの遷移で読むので、出す側の
    /// `Probe`は2つを1回のアトミックな読みで読む。
    waiting: AtomicU64,
    /// `running`を0にした`Park`のうち、まだ`WakeZero`をしていないものの数。
    owed: AtomicUsize,
    /// 起こしを渡す先の、眠りの集合。
    set: Ranked<Sleepers>,
    /// workerがほかのworkerの開いた一覧から取った仕事。
    claims: AtomicU64,
    /// `wait_join`の呼び出しの数。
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
    /// メインのworkerの`Park`が、runの外の待ち (GUI) を持つ。判定の`Own`が`running`の後に読む。4つの数と同じく`SeqCst`
    /// である (docs/spec/scheduler.mdの「信頼の一覧」のST-2)。
    holds: AtomicBool,
    /// タスクを順番に置くための数。
    next_place: AtomicU64,
}

/// workerの欄。
struct Slot {
    state: Ranked<SlotState>,
    /// 眠った形のworkerが待つ条件変数。
    ring: Condvar,
    /// 開いた一覧の仕事の数。
    listed: AtomicUsize,
    /// このworkerのdriverのwaker。driverを作ったworkerが1回だけ書く。lockなしで読むので、鳴らす所は順位2のlockを
    /// 持たない (docs/spec/scheduler.mdの「I/Oの受け持ち」)。
    waker: OnceLock<Arc<dyn IoWaker>>,
    /// このworkerのdriverが閉じるハンドルのbin。ほかのworkerはその印を見て、このworkerを起こす。
    bin: OnceLock<Arc<HostBin>>,
}

struct SlotState {
    inbox: Vec<Notice>,
    /// このworkerが出し、まだ誰も取っていない仕事。
    open: Open<Job>,
    /// workerが眠った形にあり、`running`に数えられていない。
    sleeping: bool,
    /// 誰かがこのworkerを起こした。workerは次の`Park`か`Sleep`の区間でこれを下ろす。
    woken: bool,
    /// workerは`wait_join`の中で欄の条件変数を待つ。`running`には数えられたままである。
    joining: bool,
    /// worker 0が仮想の時計を持ち、まだ集めと期限の来た持ち主の起こしを終えていない。worker 0の欄でだけ立ち、立っている
    /// 間、眠りを終えたほかのworkerは時計の門 (`Run::pass`) でこの欄の条件変数を待つ (docs/spec/scheduler.mdの「時計」)。
    advancing: bool,
}

/// `Park`の区間が読んだもの。
pub(crate) struct Parked {
    /// workerは眠った形になった。
    pub(crate) quiet: bool,
    /// それで`running`が0になった。
    pub(crate) zero: bool,
    /// 受け箱に知らせがあるか、止まりがある。
    pub(crate) other: bool,
}

/// 判定の`Own`の区間が、worker 0の欄で読んだもの。
pub(crate) struct Own {
    pub(crate) inbox: bool,
    pub(crate) woken: bool,
    pub(crate) others_running: bool,
    pub(crate) mail: bool,
    pub(crate) notice: bool,
    pub(crate) stop: bool,
    pub(crate) owed: bool,
    pub(crate) holds: bool,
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
            slots: (0..workers)
                .map(|_| Slot {
                    state: Ranked::new(SlotState {
                        inbox: Vec::new(),
                        open: Open::new(),
                        sleeping: false,
                        woken: false,
                        joining: false,
                        advancing: false,
                    }),
                    ring: Condvar::new(),
                    listed: AtomicUsize::new(0),
                    waker: OnceLock::new(),
                    bin: OnceLock::new(),
                })
                .collect(),
            running: AtomicUsize::new(workers),
            waiting: AtomicU64::new(0),
            owed: AtomicUsize::new(0),
            set: Ranked::new(Sleepers::new()),
            claims: AtomicU64::new(0),
            join_waits: AtomicU64::new(0),
            reorders: AtomicU64::new(0),
            holds_raised: AtomicU64::new(0),
            holds_lowered: AtomicU64::new(0),
            main: (seat == Seat::Separate).then(|| workers as u32 - 1),
            main_waker: waker,
            holds: AtomicBool::new(false),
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
        matches!(self.clock, RunClock::Virtual(_))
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
        match self.clock {
            RunClock::Real { .. } => k,
            RunClock::Virtual(_) | RunClock::Injected => 0,
        }
    }

    /// 2つ以上の欄があり、各workerが自分のdriverのhostになるrunか。そのrunでは、worker 0のdriverがrunのすべての操作を
    /// 持つとは限らない。
    pub(crate) fn hosts_apart(&self) -> bool {
        self.slots.len() > 1 && matches!(self.clock, RunClock::Real { .. })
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
    /// が成り立つ (worker 0でないworkerの実行待ちの列が空でない) かを書く。何も記録せず、知らせはその語に触れずに落とす
    /// (docs/spec/scheduler.mdの「runの終わり」)。
    pub(crate) fn last_pass(&self, k: u32, ready: bool) {
        let notices = self.take_notices(k);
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

    /// 開いた一覧にまだ仕事がある最初のworker。各一覧はその欄の区間で読む。
    pub(crate) fn open_left(&self) -> Option<u32> {
        (0..self.workers()).find(|&k| self.state(k as usize).open.len() != 0)
    }

    /// 受け箱に動くはずの知らせを持つ最初のworkerと、その中に`Joined`の知らせがあるか。知らせがそのworkerの最後の
    /// 取り出しの前に届いたか後に届いたかは問わない。各受け箱は、登録表の下で、その欄の区間で読む。
    pub(crate) fn inbox_left(&self) -> Option<(u32, bool)> {
        let mut registry = rank::registry(&self.shared);
        (0..self.workers()).find_map(|k| {
            let state = self.state(k as usize);
            let mut left = state
                .inbox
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

    fn state(&self, k: usize) -> Held<'_, SlotState> {
        self.slots[k].state.hold()
    }

    /// worker `k`の受け箱に知らせがある。
    pub(crate) fn has_notices(&self, k: u32) -> bool {
        !self.state(k as usize).inbox.is_empty()
    }

    /// worker `k`の受け箱の知らせを、届いた順にすべて取る。
    pub(crate) fn take_notices(&self, k: u32) -> Vec<Notice> {
        mem::take(&mut self.state(k as usize).inbox)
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
        let ring = {
            let mut state = slot.state.hold();
            state.inbox.push(notice);
            let ring = Ring::of(&state);
            if state.sleeping {
                state.woken = true;
                state.sleeping = false;
                self.running.fetch_add(1, Ordering::SeqCst);
            }
            ring
        };
        self.control.notice(k as usize);
        self.ring_after(k as usize, ring);
    }

    /// 取られた右の子の値を、`Notice::Joined`として親のworker `k`に送る。
    pub(crate) fn joined(&self, from: u32, k: u32, serial: u64, value: Moved) {
        self.send(from, k, Notice::Joined { serial, value });
    }

    /// worker `t`の欄の区間の後。眠った形から出したworkerは`ring`と同じく鳴らし、joinで待つworkerはその欄の条件変数だけ
    /// を鳴らす。それが待つのは`Park`ではなくそこだからである。
    fn ring_after(&self, t: usize, ring: Ring) {
        match ring {
            Ring::Sleeper => self.ring(t),
            Ring::Joiner => self.slots[t].ring.notify_all(),
            Ring::None => {}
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
        self.wake_in_section(t as usize, false);
    }

    /// `WakeZero`。`wake`と同じようにworker 0を起こし、同じ区間で`owed`を下げる。
    pub(crate) fn wake_zero(&self) {
        self.wake_in_section(0, true);
    }

    fn wake_in_section(&self, t: usize, owed: bool) {
        let slot = &self.slots[t];
        let ring = {
            let mut state = slot.state.hold();
            let ring = Ring::of(&state);
            state.woken = true;
            if state.sleeping {
                state.sleeping = false;
                self.running.fetch_add(1, Ordering::SeqCst);
            }
            if owed {
                self.owed.fetch_sub(1, Ordering::SeqCst);
            }
            ring
        };
        self.ring_after(t, ring);
    }

    /// `wait_join`の、通し番号`serial`の値の待ち。worker `k`の欄の区間で行う。各区間は、その`Joined`の知らせが受け箱に
    /// あれば取ってその値を返し、なければ止める語を読んで`NOTICE`のほかの止めるビットの止まりを返し、どちらでもなければ
    /// workerにjoinで待つ印を付け、`Phase::Join`を書いて条件変数で待つ。lockを放すのはその待ちだけである。待ちを出る区
    /// 間は印を下ろし、`Phase::Run`を書く。ほかの知らせと`woken`はそのままで、workerは`running`に数えられたままである (
    /// docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub(crate) fn join_wait(&self, k: u32, serial: u64, signs: &Signs) -> Result<Moved, Stop> {
        self.join_waits.fetch_add(1, Ordering::Relaxed);
        let mut state = self.state(k as usize);
        loop {
            let own = state.inbox.iter().position(
                |notice| matches!(notice, Notice::Joined { serial: s, .. } if *s == serial),
            );
            if let Some(at) = own {
                state.joining = false;
                signs.set_phase(k, Phase::Run);
                let Notice::Joined { value, .. } = state.inbox.remove(at) else {
                    unreachable!("the position is a joined notice");
                };
                return Ok(value);
            }
            if let Some(stop) = stop_of(self.control.worker_bits(k as usize)) {
                state.joining = false;
                signs.set_phase(k, Phase::Run);
                return Err(stop);
            }
            state.joining = true;
            signs.set_phase(k, Phase::Join);
            state.wait(&self.slots[k as usize].ring);
        }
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
        for t in 0..self.slots.len() {
            self.wake_in_section(t, false);
        }
    }

    /// `Park`。worker `k`の欄の1つの区間で、受け箱、`woken`、止まりを読み直す。どれかがあれば`woken`を下ろして戻る。
    /// どれも静かなら眠った形になり、`running`から抜ける。worker 0のほかのworkerは、`running`を減らす前に`owed`を上げ、
    /// 減らしても0にならなかったら下げ直す。判定の`Own`は`running`、次に`owed`を読むので、減らした後に上げると、
    /// `running`も`owed`も0で、worker 0がまだ起こされていない瞬間が残るからである (docs/spec/scheduler.mdの「眠りと起こ
    /// し」)。
    pub(crate) fn park(&self, k: u32) -> Parked {
        let k = k as usize;
        let mut state = self.state(k);
        if state.woken || !state.inbox.is_empty() || self.stopping(k) {
            state.woken = false;
            return Parked {
                quiet: false,
                zero: false,
                other: !state.inbox.is_empty() || self.stopping(k),
            };
        }
        state.sleeping = true;
        if k != 0 {
            self.owed.fetch_add(1, Ordering::SeqCst);
        }
        let zero = self.running.fetch_sub(1, Ordering::SeqCst) == 1;
        if k != 0 && !zero {
            self.owed.fetch_sub(1, Ordering::SeqCst);
        }
        Parked {
            quiet: true,
            zero,
            other: false,
        }
    }

    /// worker 0のほかのworkerの`Sleep`。眠った形が終わるまで欄の条件変数で待ち、同じ区間で`woken`を下ろして、受け箱に
    /// 知らせがあるか止まりがあるかを返す。
    pub(crate) fn sleep(&self, k: u32) -> bool {
        let k = k as usize;
        let mut state = self.state(k);
        while state.sleeping {
            state.wait(&self.slots[k].ring);
        }
        state.woken = false;
        !state.inbox.is_empty() || self.stopping(k)
    }

    /// driverの待ちが戻った後の、worker `k`の欄の区間。まだ眠った形なら、待ちは自分で戻ったので、形を終えて`running`に
    /// 数える。`woken`を下ろし、待ちが自分で戻ったか、受け箱に知らせがあるか、止まりがあるかを返す (docs/spec/scheduler.md
    /// の「眠りと起こし」)。
    pub(crate) fn woke(&self, k: u32) -> bool {
        let k = k as usize;
        let mut state = self.state(k);
        let by_itself = state.sleeping;
        if by_itself {
            state.sleeping = false;
            self.running.fetch_add(1, Ordering::SeqCst);
        }
        state.woken = false;
        by_itself || !state.inbox.is_empty() || self.stopping(k)
    }

    /// 判定の`Wait`。worker 0の眠った形が終わるまで、欄の条件変数で待つ。
    pub(crate) fn wait(&self, k: u32) {
        let k = k as usize;
        let mut state = self.state(k);
        while state.sleeping {
            state.wait(&self.slots[k].ring);
        }
    }

    /// メインのworker `k`が、`Park`が戻った後か`Pending::run`を呼んだ後に、眠りが終わったかを読む区間。何かが起こした
    /// か、受け箱に知らせがあるか、止まりの途中か、`ready` (準備のできた列が空でないか、driverに出した操作がある) なら、
    /// 眠った形にまだあれば形を終えて自分を`running`に数え、`woken`を下ろし、答えは真である。そうでなければ眠りのままで
    /// ある。仮想の時計では、真を受けた呼び手はこの区間の後で時計の門を通る (`Run::pass`。
    /// docs/spec/scheduler.mdの「メインのworkerの待ち」「時計」)。
    pub(crate) fn rise(&self, k: u32, ready: bool) -> bool {
        let mut state = self.state(k as usize);
        let asleep = state.sleeping;
        if asleep && !state.woken && state.inbox.is_empty() && !ready && !self.stopping(k as usize)
        {
            return false;
        }
        if asleep {
            state.sleeping = false;
            self.running.fetch_add(1, Ordering::SeqCst);
        }
        state.woken = false;
        true
    }

    /// 判定の`Advance`が時計を進める前の、worker 0の欄の区間。起こしや知らせ、メインのworkerの`rise`は判定の`Count`と
    /// `Own`の後にもworkerを数えるので、ここで`running`を読み直す。どれかのworkerが数えられていれば偽を返し、時計は進
    /// まない。そうでなければ同じ区間で`advancing`を立て、`free`まで、眠りを終えたほかのworkerを時計の門で止める。席に
    /// よらず同じである (docs/spec/scheduler.mdの「判定」「時計」)。
    pub(crate) fn hold(&self) -> bool {
        let mut state = self.state(0);
        if self.running.load(Ordering::SeqCst) != 0 {
            return false;
        }
        state.advancing = true;
        true
    }

    /// `hold`の止めを終え、時計の門で待つworkerを進める。判定は`Advance`のどの出口でも、集めて期限の来た持ち主を起こし
    /// た後にこれを呼ぶ。worker 0自身もこの条件変数で眠るので、鳴らすのは`notify_all`である。
    pub(crate) fn free(&self) {
        let held = std::mem::replace(&mut self.state(0).advancing, false);
        if held {
            self.slots[0].ring.notify_all();
        }
    }

    /// 時計の門。worker 0が仮想の時計を持つ間 (`hold`から`free`まで)、眠りを終えたほかのworkerはループに戻る前にここで
    /// worker 0の欄の条件変数を待つ。待つ間は何も動かさず、何も集めない。本物の時計では何も`advancing`を立てない
    /// (docs/spec/scheduler.mdの「時計」)。
    pub(crate) fn pass(&self) {
        if !self.virtual_clock() {
            return;
        }
        let mut state = self.state(0);
        while state.advancing {
            state.wait(&self.slots[0].ring);
        }
    }

    /// 判定がループに戻る区間。worker `k`がまだ眠った形なら形を終えて`running`に数え、`woken`を下ろす。
    pub(crate) fn wake_self(&self, k: u32) {
        let mut state = self.state(k as usize);
        if state.sleeping {
            state.sleeping = false;
            self.running.fetch_add(1, Ordering::SeqCst);
        }
        state.woken = false;
    }

    /// ループを出たworker `k`を`running`から抜く。眠った形なら、もう数えられていないので形を終えるだけである。
    pub(crate) fn leave(&self, k: u32) {
        let mut state = self.state(k as usize);
        if state.sleeping {
            state.sleeping = false;
        } else {
            self.running.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// 判定の`Count`。眠った形にないworkerがある。
    pub(crate) fn running(&self) -> bool {
        self.running.load(Ordering::SeqCst) != 0
    }

    /// 判定の`Lists`。どれかの欄の一覧に仕事がある。lockなしで読むのはここだけで、判定は`running`を読んだ後にだけこれ
    /// を呼ぶ (docs/spec/scheduler.mdの「信頼の一覧」のST-2)。
    pub(crate) fn any_listed(&self) -> bool {
        self.slots
            .iter()
            .any(|slot| slot.listed.load(Ordering::SeqCst) != 0)
    }

    /// 判定の`Own`。worker 0の欄の1つの区間で、自分の事実を読む。`owed`は`running`の後に読む。
    pub(crate) fn own(&self) -> Own {
        let state = self.state(0);
        let others_running = self.running.load(Ordering::SeqCst) != 0;
        let owed = self.owed.load(Ordering::SeqCst) != 0;
        let holds = self.holds.load(Ordering::SeqCst);
        Own {
            inbox: !state.inbox.is_empty(),
            woken: state.woken,
            others_running,
            mail: self.shared.mail.pending(),
            notice: self.control.worker_bits(0) & Control::NOTICE != 0,
            stop: self.stopping(0),
            owed,
            holds,
        }
    }

    /// `holds`を`on`にし、前の値を返す。それを下ろす呼び出し側はworker 0を起こす (docs/spec/scheduler.mdの「ゲート」)。
    pub(crate) fn swap_holds(&self, on: bool) -> bool {
        let before = self.holds.swap(on, Ordering::SeqCst);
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
        self.holds.load(Ordering::SeqCst)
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

    pub(crate) fn raise_sleepers(&self) {
        self.waiting.fetch_add(SLEEPER, Ordering::SeqCst);
    }

    pub(crate) fn lower_sleepers(&self) {
        let before = self.waiting.fetch_sub(SLEEPER, Ordering::SeqCst);
        debug_assert!(before >= SLEEPER, "sleepers underflows");
    }

    pub(crate) fn raise_searching(&self) {
        self.waiting.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) fn lower_searching(&self) {
        let before = self.waiting.fetch_sub(1, Ordering::SeqCst);
        debug_assert!(
            !before.is_multiple_of(SLEEPER),
            "searching underflows into sleepers"
        );
    }

    /// 出す側の`Probe`。眠ったworkerがいて探すworkerがいないかを、1回の読みで読む。
    pub(crate) fn probe(&self) -> bool {
        let waiting = self.waiting.load(Ordering::SeqCst);
        let (sleepers, searching) = (waiting >> 32, waiting as u32);
        sleepers != 0 && searching == 0
    }

    /// worker `k`の欄の、開いた一覧の上の1つの区間。`listed`は同じ区間で書くので、lockが空いているときはいつも一覧の長
    /// さである (docs/spec/scheduler.mdの「仕事の一覧」)。
    pub(crate) fn list<R>(&self, k: u32, f: impl FnOnce(&mut Open<Job>) -> R) -> R {
        let slot = &self.slots[k as usize];
        let mut state = slot.state.hold();
        let r = f(&mut state.open);
        slot.listed
            .store(state.open.len() as usize, Ordering::SeqCst);
        r
    }

    /// runのworker。worker 0を含む。
    pub(crate) fn workers(&self) -> u32 {
        self.slots.len() as u32
    }

    /// workerがほかのworkerの一覧から仕事を取った。
    pub(crate) fn claimed(&self) {
        self.claims.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn claims(&self) -> u64 {
        self.claims.load(Ordering::Relaxed)
    }

    /// 眠りの集合の区間。
    pub(crate) fn sleepers_set(&self) -> Held<'_, Sleepers> {
        self.set.hold()
    }
}

/// 欄の区間の後にすること。
#[derive(Clone, Copy)]
enum Ring {
    /// 区間がworkerを眠った形から出した。
    Sleeper,
    /// workerは`wait_join`で待つ。
    Joiner,
    None,
}

impl Ring {
    /// 区間の中で、眠った形を変える前に読む。
    fn of(state: &SlotState) -> Ring {
        if state.sleeping {
            Ring::Sleeper
        } else if state.joining {
            Ring::Joiner
        } else {
            Ring::None
        }
    }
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

/// `waiting`の中の`sleepers`の単位。
const SLEEPER: u64 = 1 << 32;

/// workerが何をしているか (docs/spec/scheduler.mdの「フック」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    /// 項かループを動かす。
    Run,
    /// 空きのworkerのインタプリタを動かす。眠った形で待つ間も含む。worker 0では判定も含む。
    Idle,
    /// driverの操作を待つ。ここで宣言し、書くのはこのスケジューラではなくプロファイラのguardである。自分のdriverで
    /// 眠るworkerは`Idle`を示す。
    Io,
    /// joinで、取られた右の子の値を待つ。
    Join,
    /// メインのworkerが`Park`で待つ。
    Park,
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
        match self.signs[k as usize].phase.load(Ordering::Relaxed) {
            0 => Phase::Run,
            1 => Phase::Idle,
            2 => Phase::Io,
            3 => Phase::Join,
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

    use super::{Cause, Run, Stopped};
    use crate::cells::HostBin;
    use crate::driver::Clock;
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
        let run = Run::separate(control, 1, Clock::Real.start(), Some(Arc::new(Panics)));
        let counts = Arc::new(Counts::default());
        run.publish(0, Arc::new(Panics), bin());
        run.publish(1, counts.clone(), bin());
        assert!(run.park(0).quiet);
        run.wake(0);
        assert_eq!(
            run.take_stop(),
            Some(Stopped {
                worker: 0,
                cause: Cause::Fault(RunFault::Driver("the driver's waker panicked".to_string())),
            })
        );
        assert!(run.stopped(0));
        assert!(run.park(1).quiet);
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

    /// 静止で仕事を待てる残りは、runの最初の静止が決めた1つの期限から測る。後の静止はその期限までの残りを受け取り、
    /// 期限の後では0を受け取る (docs/spec/scheduler.mdの「runの終わり」)。
    #[test]
    fn every_quiescence_wait_shares_one_job_deadline() {
        use std::time::Duration;

        let control = Arc::new(Control::new(Limits::default()));
        let run =
            Run::new(control, 2, Clock::Virtual.start()).with_io(None, Duration::from_secs(1));
        let ms = Duration::from_millis;
        assert_eq!(run.job_wait(ms(10)), ms(1000));
        assert_eq!(run.job_wait(ms(400)), ms(610));
        assert_eq!(run.job_wait(ms(2000)), Duration::ZERO);
    }
}
