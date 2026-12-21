//! 実行の設定と結果の型 (docs/spec/scheduler.mdの「`RunStats`」と「runの手順」)。実行系はこの型で実行を頼み、結果を受け取る。

use std::sync::Arc;
use std::time::Duration;

use eml_heap::{Control, Limits};
use eml_io::{Clock, Doorbell};

use crate::driver::{JOB_QUIESCE_LIMIT, VirtualSignal};
use crate::park::ParkFactory;

/// 実行の仕事の回数と、同時に生きていたヒープの物体の数の最大。検査モードだけで数える。
/// 各欄の意味と出どころは docs/spec/scheduler.md の「`RunStats`」にある。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunStats {
    pub evidence_steps: u64,
    pub yields: u64,
    pub yield_frames: u64,
    /// 中断の巻き戻しで外したフレームの数。`ApplyRest` の枠も数える。
    pub unwound_frames: u64,
    pub string_bytes_copied: u64,
    pub rc_increments: u64,
    pub rc_decrements: u64,
    pub boxes: u64,
    pub unboxes: u64,
    pub allocations: u64,
    /// token の箱を使った `con` の回数。空の token で確保した `con` は数えない。
    pub reuses: u64,
    pub peak_objects: u64,
    /// `Async` が作ったタスクのセルの数。
    pub tasks: u64,
    /// `Async` の待ち、`yield_now`、`sleep_ms`、`drain_within`、channel の待ち、driver の操作の待ち、シグナルの待ちの数。
    /// driver の操作の待ちは `io_wait` と `io_wait_until` の呼び出しの数で、操作が終わっていて継続を渡さずに続けた待ちも
    /// 数える。ほかの待ちは継続をランタイムに渡した数である。
    pub parks: u64,
    /// スコープの最初の失敗より後の、タスクの失敗の数。
    pub dropped_failures: u64,
    /// 取り消しが届いた回数。待つ前に取り消しを見つけた `park`、`park_time`、`park_drain`、`park_send`、`park_recv`、
    /// `park_io`、`park_io_until`、`park_signal`、mail の処理が外した待ちと取り消しを頼んだ操作の待ち、取り消しで
    /// 再開する `yield_now` (速い道が譲る `reschedule` は除く)、真を返した `cancel_point`、偽を返した `claim_scope` を
    /// 数える (docs/spec/scheduler.md の「`RunStats`」)。
    pub cancels: u64,
    /// `await_time` と `await_io_until` が求めた、`ms` が正の待ちの数。待つ前に取り消しが見つかった待ちは数えない。
    /// 操作がもう終わっていて輪に載せなかった待ちと、`io_wait_until` の速い道で続けた待ちも数える。
    pub timers: u64,
    /// `share` が rc を負にした物体の数。
    pub shared_objects: u64,
    /// `par`のforkを昇格した回数 (docs/spec/scheduler.mdの「`RunStats`」)。
    pub promotions: u64,
    /// `std.Chan` の速い道が品物を積んだ回数と取った回数の和。
    pub channel_ops: u64,
    /// `send` と `recv` が継続を `park_send`、`park_recv` に渡した回数。`parks` にも数える。
    pub channel_waits: u64,
    /// run の終わりに放した channel の数。閉じなかった channel と、閉じても品物の残った channel を数える。
    pub channels_swept: u64,
    /// 終わった driver の操作の数。受け付けで終わった操作と、driver から取り出して記録に当てた完了の和である。
    /// `quiesce` が捨てた完了は数えない。
    pub completions: u64,
}

impl RunStats {
    /// 欄の名前と値を宣言の順に返す。`eml run --stats` の出力はこれを並べるだけなので、欄を足したらここにも足す
    /// (長さの型が数の食い違いを止める)。
    pub fn fields(&self) -> [(&'static str, u64); 23] {
        [
            ("evidence_steps", self.evidence_steps),
            ("yields", self.yields),
            ("yield_frames", self.yield_frames),
            ("unwound_frames", self.unwound_frames),
            ("string_bytes_copied", self.string_bytes_copied),
            ("rc_increments", self.rc_increments),
            ("rc_decrements", self.rc_decrements),
            ("boxes", self.boxes),
            ("unboxes", self.unboxes),
            ("allocations", self.allocations),
            ("reuses", self.reuses),
            ("peak_objects", self.peak_objects),
            ("tasks", self.tasks),
            ("parks", self.parks),
            ("dropped_failures", self.dropped_failures),
            ("cancels", self.cancels),
            ("timers", self.timers),
            ("shared_objects", self.shared_objects),
            ("promotions", self.promotions),
            ("channel_ops", self.channel_ops),
            ("channel_waits", self.channel_waits),
            ("channels_swept", self.channels_swept),
            ("completions", self.completions),
        ]
    }
}

/// 1回の実行の結果。`exit` で終わったら、その終了コードを持つ (docs/spec/scheduler.md の「`RunStats`」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finished {
    pub stats: RunStats,
    pub exit: Option<i64>,
    /// このrunが始めに作ったworkerの数。worker 0とメインのworkerは数えない
    /// (docs/spec/scheduler.mdの「runの手順」)。
    pub workers: usize,
    /// この run が、`start` を実行した worker と違う worker に置いた `Async` のタスクの数
    /// (docs/spec/tasks.md の「`Async` のタスク」)。
    pub placed_tasks: u64,
    /// このrunが始めた固定したタスクの数。`Async.start_on_main`で始めたタスクと、固定したタスクが始めたタスクを
    /// 数える (docs/spec/tasks.mdの「`Async`のタスク」)。
    pub pinned_tasks: u64,
    /// runの外の待ちの印(`Run.holds`)を立てた回数と、下ろした回数。立てるのは`want_gui_raw`、下ろすのは回収、
    /// `abandon_raw`、作るときの誤りを返す`open_ui_raw`である。期間がつながる2つの`Gui.run`では1回立てて1回下ろす
    /// (docs/spec/native.mdの「GUIのPark」)。
    pub holds_raised: u64,
    pub holds_lowered: u64,
    /// workerがほかのworkerの開いた一覧から取った仕事の数。スケジューラが`sequence::Counts`の`claims`に数えるもの
    /// (docs/spec/scheduler.mdの「runの手順」)。
    pub claims: u64,
    /// 条件変数で待った`fork::wait_join`の呼び出しの数。スケジューラが`sequence::Counts`の`join_waits`に数えるもの
    /// (docs/spec/scheduler.mdの「runの手順」)。
    pub join_waits: u64,
    /// 準備のできた列の頭でない項の選びの数と、128より短い予算が切れた数 (エントリごとに1回) の和。スケジューラが
    /// `sequence::Counts`の`reorders`に数えるもの (docs/spec/scheduler.mdの「runの手順」)。
    pub reorders: u64,
}
impl Finished {
    /// `load_only`の実行の結果。`main`を実行していないので、数はすべて0で`exit`はない。
    pub fn not_run() -> Finished {
        Finished {
            stats: RunStats::default(),
            exit: None,
            workers: 0,
            placed_tasks: 0,
            pinned_tasks: 0,
            holds_raised: 0,
            holds_lowered: 0,
            claims: 0,
            join_waits: 0,
            reorders: 0,
        }
    }
}

/// スケジュールの方針の選び方。`RunConfig::with_sched`で選ぶ。`eml run`は既定の`InOrder`で動く。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sched {
    /// 準備のできた列の頭を取り、項の予算は切れない (docs/spec/scheduler.mdの「フック」)。
    #[default]
    InOrder,
    /// seedで決まる擬似乱数で、次の項と各項の予算を引く (docs/spec/scheduler.mdの「フック」)。
    Seeded(u64),
}

impl Sched {
    /// テストの driver に渡す seed。seed の方針のときだけある (docs/spec/io.md の「時計と driver」)。
    pub fn seed(self) -> Option<u64> {
        match self {
            Sched::Seeded(seed) => Some(seed),
            Sched::InOrder => None,
        }
    }
}

/// runを呼んだスレッドと、`main`を動かすworker 0の関係。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seat {
    /// runを呼んだスレッドがworker 0を兼ねる。
    Merged,
    /// runを呼んだスレッドがメインのworkerになり、worker 0は別のスレッドで動く。
    Separate,
}

/// コンパイルモード。マシンが生きている間は変わらない (docs/spec/native.mdの「コンパイルモード」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompileMode {
    Release,
    Debug,
}

/// 実行の設定。上限は`Control`が持つので、ここに上限の欄は置かない。`file_root`はHostが持つ
/// (docs/spec/scheduler.mdの「runの手順」)。写した設定は同じ`Control`を分け合うので、写した設定で2つのrunを同時に
/// 動かさない (docs/spec/object-model.mdの「実行の制御」)。
#[derive(Clone)]
#[non_exhaustive]
pub struct RunConfig {
    /// コンパイルモード。debugは検査モードのコードを走らせ、releaseは速いモードのコードを走らせる
    /// (docs/spec/native.mdの「コンパイルモード」)。
    pub mode: CompileMode,
    /// 読み込みまでして`main`を実行せずに戻る。実行系の`execute`が見る (docs/spec/native.mdの「`--load-only`」)。
    pub load_only: bool,
    /// 表を明示して求める。releaseモードでは表を作らせ、Rustのdebugビルドでは、どのモードでも、表がコードを変えないことを
    /// 2回目のコンパイルで確かめさせる。debugモードは、これがなくても表を作る。JITのホストの`eml_jit`だけが見る
    /// (docs/spec/native.mdの「出どころの表」)。
    pub origins: bool,
    /// workerが自分を登録する記録。既定は`None`である。写した設定は、同じ`Control`と同じように同じ記録を分け合う。
    /// スケジューラは型を名指すだけで、呼ぶのはエンジンだけである (docs/spec/native.mdの「プロファイルの登録」)。
    #[cfg(eml_prof)]
    pub prof: Option<eml_prof::Sampler>,
    /// 止める理由のビットは`Control::clear`でしか下りないので、`Control`を次の実行に使うのは、呼ぶ側がビットを下ろした
    /// 後である。終わりの欄は実行の始めに開くので、使い回しの妨げにならない。`clone`した設定は同じ`Control`を指す。
    pub control: Arc<Control>,
    /// タスクを切り替える方針。既定は列の順に動かす`Sched::InOrder`である。
    pub sched: Sched,
    /// タイマーが使う時計。`RunConfig::new`で選ぶ。
    pub clock: Clock,
    /// 監視のスレッドを起こす自己パイプ。シグナルのハンドラと同じものを渡す。既定はなしで、監視のスレッドは刻みで
    /// シグナルを見に行く。本物の時計のrunとworkerを2つ以上持てるrunに渡すと、runの始めに監視のスレッドが
    /// 起きる。そのため、止める語を立てる者は時計によらず自己パイプも鳴らす
    /// (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)。
    pub doorbell: Option<Arc<Doorbell>>,
    /// 仮想のシグナルの予定。既定は空で、テストのハーネスだけが使う (docs/spec/tasks.md の「時間の待ち」)。
    pub signals: Vec<VirtualSignal>,
    /// 静止が走っている`Op::Job`を待つ長さで、runのすべての静止が分け合う。既定は1秒である。過ぎても残る仕事は
    /// 見捨て、runはそれでもほかと同じ終わり方で終わる (docs/spec/io.mdの「時計と driver」)。
    pub job_budget: Duration,
    /// runを呼んだスレッドとworker 0の関係。既定は`Seat::Merged`で、`execute`はいつも`Seat::Separate`にする
    /// (docs/spec/scheduler.mdの「メインのworker」)。
    pub seat: Seat,
    /// 分かれたrunのメインのworkerの`Park`を作るもの。既定は`None`で、`DefaultPark`を使う。合わせたrunは使わない
    /// (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
    pub main_park: Option<ParkFactory>,
}

impl RunConfig {
    /// `clock`で始める設定。ほかの欄は各欄の説明にある既定である。時計に既定はないので`Default`は持たない。
    pub fn new(clock: Clock) -> RunConfig {
        RunConfig {
            mode: CompileMode::Release,
            load_only: false,
            origins: false,
            #[cfg(eml_prof)]
            prof: None,
            control: Arc::new(Control::new(Limits::default())),
            sched: Sched::InOrder,
            clock,
            doorbell: None,
            signals: Vec::new(),
            job_budget: JOB_QUIESCE_LIMIT,
            seat: Seat::Merged,
            main_park: None,
        }
    }

    pub fn with_mode(mut self, mode: CompileMode) -> RunConfig {
        self.mode = mode;
        self
    }

    /// 出どころの表を作るか。決めるのはここだけで、debugモードは`origins`によらず作る
    /// (docs/spec/native.mdの「コンパイルモード」)。
    pub fn builds_origins(&self) -> bool {
        self.origins || self.mode == CompileMode::Debug
    }

    pub fn with_load_only(mut self, load_only: bool) -> RunConfig {
        self.load_only = load_only;
        self
    }

    pub fn with_origins(mut self, origins: bool) -> RunConfig {
        self.origins = origins;
        self
    }

    #[cfg(eml_prof)]
    pub fn with_prof(mut self, prof: eml_prof::Sampler) -> RunConfig {
        self.prof = Some(prof);
        self
    }

    pub fn with_control(mut self, control: Arc<Control>) -> RunConfig {
        self.control = control;
        self
    }

    pub fn with_sched(mut self, sched: Sched) -> RunConfig {
        self.sched = sched;
        self
    }

    pub fn with_clock(mut self, clock: Clock) -> RunConfig {
        self.clock = clock;
        self
    }

    pub fn with_doorbell(mut self, doorbell: Arc<Doorbell>) -> RunConfig {
        self.doorbell = Some(doorbell);
        self
    }

    pub fn with_signals(mut self, signals: Vec<VirtualSignal>) -> RunConfig {
        self.signals = signals;
        self
    }

    pub fn with_job_budget(mut self, job_budget: Duration) -> RunConfig {
        self.job_budget = job_budget;
        self
    }

    pub fn with_seat(mut self, seat: Seat) -> RunConfig {
        self.seat = seat;
        self
    }

    pub fn with_main_park(mut self, main_park: ParkFactory) -> RunConfig {
        self.main_park = Some(main_park);
        self
    }
}
