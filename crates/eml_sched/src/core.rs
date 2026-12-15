//! workerが自分で持つスケジューラの部分 (docs/spec/scheduler.mdの「もの」)。持つのはworkerのスレッドだけである。`Env`が
//! factoryに渡し、`Exec::with`が項の間に貸す。

use std::cell::{RefCell, RefMut};
use std::collections::VecDeque;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Duration;

use eml_heap::{Control, Ctx, IoDriver, Mode, Stop};
use eml_steps::hand::Hand;

use crate::cells::{self, CellRef, Here, IoWork, Runnable, Shared};
use crate::driver::{RunClock, ceil_ms, floor_ms};
use crate::error::RunFault;
use crate::hosting::Hosting;
use crate::job::{End, Entry, EntryKind, Job};
use crate::park::PollSource;
use crate::policy::{FULL_BUDGET, Point, Policy, ShellPoint};
use crate::rank;
use crate::run::{Cause, Mailer, Notice, Run, Signs};

/// worker `k`の核。`Send`ではなく、workerのスレッドにとどまり、そこで落とす。
pub struct WorkerCore<P> {
    index: u32,
    policy: P,
    control: Arc<Control>,
    run: Arc<Run>,
    signs: Arc<Signs>,
    mailer: Mailer,
    /// 準備のできた項。持ち主のworkerだけが触れる。
    ready: VecDeque<Entry>,
    /// `main`の項が置いた根のスコープ。
    root: Option<CellRef>,
    /// workerは項を動かすか完了を集めたので、mailを見る借りがある。借りは、mailに項を見つけた`Look`か、次に受け箱を
    /// 取るとき (受け箱の手順か`collect`) に返す (docs/spec/scheduler.mdの「workerのループ」)。
    owes_mail: bool,
    /// 何も取らなかった最後の`Detached`の後に、このworkerがセルの仕事を積んだ (`plan::Facts.own`)。
    own: bool,
    /// ほかのworkerの一覧を次に走査するときの始めの欄。
    victim: u32,
    /// 動いている仕事の項が置いた終わり。
    end: Option<End>,
    /// 動いている項の操作の予算。タスクの項が開くときに方針から引き、ほかの項では`None`、つまり切れない予算である。
    budget: Option<Budget>,
    /// このworkerのdriver。このworkerのスレッドで作り、落とす。エンジンの行が`here`と一緒に借りられるように、
    /// `RefCell`に置く。
    hosting: RefCell<Hosting>,
    /// このworkerの手。forkとjoinの速い道はこれでkitを持ち上げ、カーネルの欄の関数を呼ぶ前には`run`がkitを席に戻す
    /// (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    hand: Hand<Job>,
    on_its_thread: PhantomData<*const ()>,
}

impl<P: Policy> WorkerCore<P> {
    pub(crate) fn new(
        index: u32,
        policy: P,
        control: Arc<Control>,
        run: Arc<Run>,
        signs: Arc<Signs>,
    ) -> WorkerCore<P> {
        WorkerCore {
            index,
            policy,
            control,
            mailer: Mailer::new(run.clone(), index),
            hand: run.hand(index),
            run,
            signs,
            ready: VecDeque::new(),
            root: None,
            owes_mail: false,
            own: false,
            victim: 0,
            end: None,
            budget: None,
            hosting: RefCell::new(Hosting::new(None)),
            on_its_thread: PhantomData,
        }
    }

    /// `sequence::run`に渡されたdriver `driver`を持つ核。そのrunのworkerはworker 0だけである。
    pub(crate) fn with_driver(self, driver: Option<Box<dyn IoDriver>>) -> WorkerCore<P> {
        *self.hosting.borrow_mut() = Hosting::new(driver);
        self
    }

    /// workerの番号`k`。その欄と止める語を指す。論理的なworker IDではない。
    pub fn index(&self) -> u32 {
        self.index
    }

    pub fn control(&self) -> &Arc<Control> {
        &self.control
    }

    /// runの登録表とそのmail。エンジンの行がこれで登録表をlockするのは、スケジューラのlockを1つも持たないときだけで
    /// ある。そのlockを持つ間、行は登録表を取る核のメソッド (`own_driver`の最初の呼び出し、`open_gate`、
    /// `release_gate`、タイマーのある区画の上の`now_floor`と`now_ceil`) を呼ばない。表明は行自身のlockを見ないので、
    /// そうした呼び出しは自分で行き詰まる (docs/spec/scheduler.mdの「lockの順位」)。
    pub fn shared(&self) -> &Arc<Shared> {
        self.run.shared()
    }

    /// このworkerのフックの値。runの外でも読める。
    pub fn signs(&self) -> &Arc<Signs> {
        &self.signs
    }

    /// このworkerのスタックの最も低いアドレス`base`と最も高いアドレス`top`を、フックの値に書く。エンジンは、測った
    /// workerごとに1回だけ書く。スケジューラはこれを読まない (docs/spec/scheduler.mdの「フック」)。
    pub fn set_stack(&self, base: usize, top: usize) {
        self.signs.set_stack(self.index, base, top);
    }

    /// `cells`の関数に渡す、このworkerの`Here`。
    ///
    /// # Safety
    /// 返す値は`cells`の関数にだけ渡す (docs/spec/scheduler.mdの「信頼の一覧」のSM-7)。
    pub unsafe fn here(&self) -> Here<'_> {
        Here {
            me: self.index,
            host: self.host(),
            mail: &self.run.shared().mail,
            post: &self.mailer,
        }
    }

    /// このworkerのタスクが新しいハンドルを作る操作を受け付けるworker。本物の時計ではこのworker、ほかの時計ではworker 0
    /// である。既にあるハンドルを引く操作は、ハンドルを縛ったworkerが受け付ける (docs/spec/scheduler.mdの「I/Oの受け持ち」)。
    pub fn host(&self) -> u32 {
        self.run.io_worker(self.index)
    }

    /// このworkerのdriverを貸す。自分のhostであるworkerは、まだ持たなければ、runの時間の基準からこのスレッドで作る。
    /// 仮想の時計のworker 0のほかのworkerは持たず、`None`を返す。返した借用を持つ間にもう一度呼ぶと、内部の誤りを
    /// 返す。作れなかったdriverは`RunFault::Driver`である (docs/spec/scheduler.mdの「I/Oの受け持ち」)。
    ///
    /// # Safety
    /// 呼ぶ側は、driverの`submit`、`cancel`、`completions`、`wait`、`quiesce`に、借用を`cells`の関数に渡すことでだけ
    /// 届く。そのモジュールの「呼ぶ側の約束」の下である。driverのほかのメソッドは自分で呼んでよい。どのworkerの記録も
    /// 1つの鍵の空間を分け合い、本物の時計では各workerが自分のdriverを持つ。ほかの記録の鍵で手で出した操作はここで
    /// 受け付けられ、その完了は、記録のhostがまだほかのdriverにbufferを貸している間に、その記録を終える (`cells`のC3、
    /// docs/spec/scheduler.mdの「信頼の一覧」のSM-7)。
    pub unsafe fn own_driver(
        &self,
    ) -> Result<Option<RefMut<'_, dyn IoDriver + 'static>>, RunFault> {
        let mut hosting = self.hosting()?;
        if hosting.driver(&self.run, self.index, true)?.is_none() {
            return Ok(None);
        }
        Ok(RefMut::filter_map(hosting, |hosting| {
            hosting.completing().map(|(driver, _)| driver)
        })
        .ok())
    }

    /// runの時間の基準の今を、切り捨てたミリ秒で読む。満期を判定し、期限と比べるときの今である
    /// (docs/spec/scheduler.mdの「時計」)。渡されたdriverでは時計はそのdriverのものなので、`own_driver`の借用を持つ間は
    /// 内部の誤りである。エンジンの行は、driverを借りる前に時計を読む。
    pub fn now_floor(&self) -> Result<u64, RunFault> {
        self.now().map(floor_ms)
    }

    /// runの時間の基準の今を、切り上げたミリ秒で読む。タイマーを登録するときの今で、本物の時計では期限が早く来ない
    /// (docs/spec/scheduler.mdの「時計」)。渡されたdriverでは時計はそのdriverのものなので、`own_driver`の借用を持つ間は
    /// 内部の誤りである。エンジンの行は、driverを借りる前に時計を読む。
    pub fn now_ceil(&self) -> Result<u64, RunFault> {
        self.now().map(ceil_ms)
    }

    /// runの時間の基準の今。渡されたdriverの時計だけは、そのdriverに聞く。
    fn now(&self) -> Result<Duration, RunFault> {
        match self.run.clock() {
            RunClock::Injected => {
                let hosting = self
                    .hosting
                    .try_borrow()
                    .map_err(|_| RunFault::Internal("the worker's driver is lent twice"))?;
                self.run.clock().now(hosting.existing())
            }
            clock => clock.now(None),
        }
    }

    /// このworkerのdriverの欄。エンジンが借用を持ったままなら、内部の誤りである。
    pub(crate) fn hosting(&self) -> Result<RefMut<'_, Hosting>, RunFault> {
        self.hosting
            .try_borrow_mut()
            .map_err(|_| RunFault::Internal("the worker's driver is lent twice"))
    }

    /// このworkerのdriverで`deadline`まで待つ (`IoDriver::wait`)。driverを持たなければ`None`で、ここではdriverを作らない。
    /// 眠りの待ち、判定の待ち、メインのworkerの`default_wait`はどれもこれを通す。
    pub(crate) fn wait_in_driver(&self, deadline: Option<u64>) -> Option<Result<bool, RunFault>> {
        let mut hosting = match self.hosting() {
            Ok(hosting) => hosting,
            Err(fault) => return Some(Err(fault)),
        };
        match hosting.driver(&self.run, self.index, false) {
            Ok(Some(driver)) => Some(
                driver
                    .wait(deadline)
                    .map_err(|e| RunFault::Driver(e.to_string())),
            ),
            Ok(None) => None,
            Err(fault) => Some(Err(fault)),
        }
    }

    /// このworkerがdriverを持てば、待たずに1回それに問う (期限が今の`IoDriver::wait`)。driverから完了は取らず、番の
    /// `Look`が`running`に数えられた後で集める。源に残った起こしもここで取る。メインのworkerを起こすとdriverのwakerも
    /// 鳴るので、取らなければ源は読めるままになり、源を見張る`Park`は`run`を呼び続ける。メインのworkerの`Park`が
    /// 呼ぶ`run`の始めに使う (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
    pub(crate) fn look_once(&self) -> Result<(), RunFault> {
        if self.hosting()?.existing().is_none() {
            return Ok(());
        }
        let now = self.now_floor()?;
        self.wait_in_driver(Some(now)).transpose().map(drop)
    }

    /// 自分のhostであるworkerが、まだdriverを持たなければこのスレッドで作る。作れないworkerでは何もしない。
    pub(crate) fn make_driver(&self) -> Result<(), RunFault> {
        self.hosting()?.driver(&self.run, self.index, true)?;
        Ok(())
    }

    /// 眠った形になる前の用意。自分の区画に期限があれば、自分のhostであるworkerはdriverを作る。wakerを置いてから眠る
    /// ので、眠った後の起こしもdriverの期限までの待ちを終わらせる。仮想の時計のworker 0は、runのただ1つのdriverを持ち、
    /// 判定がどの区画の期限へも時計を進めるので、ほかの区画の期限のためには判定が期限を読む所 (`Registry`) で作る (
    /// docs/spec/scheduler.mdの「時計」)。
    pub(crate) fn ready_for_deadline(&self) -> Result<(), RunFault> {
        if self.own_deadline().is_some() {
            self.make_driver()?;
        }
        Ok(())
    }

    /// 自分の区画のいちばん早いタイマーの期限。
    pub(crate) fn own_deadline(&self) -> Option<u64> {
        rank::registry(self.shared()).next_deadline(self.index as usize)
    }

    /// どの区画かのいちばん早いタイマーの期限。仮想の時計はそこまで進む。
    pub(crate) fn first_deadline(&self) -> Option<u64> {
        rank::registry(self.shared())
            .deadlines()
            .map(|(_, deadline)| deadline)
            .min()
    }

    /// 自分の区画のタイマーの期限が来たか。
    pub(crate) fn timer_due(&self) -> bool {
        self.own_deadline()
            .is_some_and(|deadline| self.now_floor().is_ok_and(|now| now >= deadline))
    }

    /// このworkerのdriverに集めるものがあるか。driverを貸している間は偽である。
    pub(crate) fn to_collect(&self) -> bool {
        self.hosting
            .try_borrow()
            .is_ok_and(|hosting| hosting.to_collect(&self.run, self.index))
    }

    /// メインのworkerのdriverが待つOSの源。
    pub(crate) fn poll(&self) -> Option<PollSource> {
        self.hosting
            .try_borrow()
            .ok()
            .and_then(|hosting| hosting.poll())
    }

    /// メインのworkerの`Pending::run`が答える待ちの上限。driverを持てば自分の区画のいちばん早い期限までで、OSの源のない
    /// driverが保留の操作を持てば`MAIN_POLL_CAP`で切る (docs/spec/scheduler.mdの「メインのworkerの待ち」)。driverを持たない
    /// メインのworkerの期限は、worker 0が仮想の時計を進めて起こす。
    pub(crate) fn wait_cap(&self) -> Option<Duration> {
        let (driven, poll) = {
            let hosting = self.hosting.try_borrow().ok()?;
            (hosting.existing().is_some(), hosting.poll_cap())
        };
        let until = match self.own_deadline() {
            Some(deadline) if driven => {
                Some(Duration::from_millis(deadline).saturating_sub(self.now().ok()?))
            }
            _ => None,
        };
        match (until, poll) {
            (Some(until), Some(poll)) => Some(until.min(poll)),
            (until, poll) => until.or(poll),
        }
    }

    /// `cells`が返した仕事を、準備のできた列の後ろに積む。積んだ項は語の参照を持つ。
    pub fn schedule(&mut self, run: Runnable) {
        let (cell, worker, kind, word) = match run {
            Runnable::Start {
                cell,
                worker,
                closure,
            } => (cell, worker, EntryKind::Start, closure),
            Runnable::Resume {
                cell,
                worker,
                k,
                wake,
            } => (cell, worker, EntryKind::Resume { wake }, k),
            Runnable::ResumeIo {
                cell,
                worker,
                k,
                wake,
                op,
            } => (cell, worker, EntryKind::ResumeIo { wake, op }, k),
        };
        self.ready.push_back(Entry {
            cell,
            worker,
            kind,
            word,
        });
    }

    /// 根のスコープを`scope`にする。`main`の項が呼ぶ。ループはそれを`main`が戻ったときに1回だけ読むので、後の呼び出しは
    /// 何も変えない (docs/spec/scheduler.mdの「根」)。
    pub fn set_root(&mut self, scope: CellRef) {
        self.root = Some(scope);
    }

    pub(crate) fn root(&self) -> Option<CellRef> {
        self.root
    }

    /// このworkerが今始めるタスクを持つworker。固定したタスクではメインのworker、ほかではworker 1..N-1の次のものであ
    /// る。固定しないタスクのための呼び出しはそのたびに順番を進めるので、`start`はタスクごとに1回これを呼ぶ
    /// (docs/spec/scheduler.mdの「メインのworker」)。
    pub fn next_owner(&mut self, pinned: bool) -> u32 {
        self.run.next_owner(pinned)
    }

    /// 登録表にゲートを開き、その番号を返す (docs/spec/scheduler.mdの「ゲート」)。
    pub fn open_gate(&mut self) -> i64 {
        rank::registry(self.shared()).open_gate().encode()
    }

    /// ゲート`gate`を放す。もう放したゲートはそのままにする。タスクが待つゲートは、runを止める誤りである。
    pub fn release_gate(&mut self, gate: i64) -> Result<(), RunFault> {
        Ok(rank::registry(self.shared()).release_gate(gate)?)
    }

    /// ゲート`gate`に知らせる。待つタスクを起こすか、旗を立てる。放したゲートはそのままにする。起こしたタスクがこの
    /// workerのものなら準備のできた列に積み、ほかのworkerのものならそのworkerに送る。
    pub(crate) fn poke(&mut self, gate: i64) -> Result<(), RunFault> {
        let mut out = Vec::new();
        {
            // SAFETY: `Here`は`cells`の関数にだけ渡す (SM-7)。
            let here = unsafe { self.here() };
            let mut registry = rank::registry(self.shared());
            let mut woken = Vec::new();
            registry.poke_gate(gate, &mut woken)?;
            registry.route(&mut woken, &here, &mut out)?;
        }
        for run in out {
            self.schedule(run);
        }
        Ok(())
    }

    /// runの`holds`を`on`にし、前の値を返す。立っていたものを下ろすときは、同じカーネルの呼び出しの中でworker 0を起こす
    /// ので、判定はそれを読み直す (docs/spec/scheduler.mdの「ゲート」)。
    pub fn swap_holds(&mut self, on: bool) -> bool {
        self.run.swap_holds(on)
    }

    pub fn holds(&self) -> bool {
        self.run.holds()
    }

    /// 受け渡しの起こしと同じく、worker `worker`をその欄の1つの区間で起こす。runにないworkerは内部の誤りである。
    pub fn wake(&mut self, worker: u32) {
        if worker >= self.run.workers() {
            self.run.record(
                self.index,
                Cause::Fault(RunFault::Internal(
                    "a worker the run does not have is woken",
                )),
            );
            return;
        }
        self.run.wake(worker);
    }

    /// 動いている仕事の項の終わりを`end`にする。仕事の項は戻る前にこれを呼び、ループは項を閉じるときに終わりを移す
    /// (docs/spec/scheduler.mdの「仕事の一覧」)。終わりが満たすことは、docs/spec/scheduler.mdの「信頼の一覧」のSM-5にある。
    pub fn set_end(&mut self, end: End) {
        assert!(self.end.is_none(), "an item sets its end twice");
        self.end = Some(end);
    }

    pub(crate) fn take_end(&mut self) -> Option<End> {
        self.end.take()
    }

    pub(crate) fn own(&self) -> bool {
        self.own
    }

    pub(crate) fn set_own(&mut self, own: bool) {
        self.own = own;
    }

    /// 次の走査が一覧を訪れる順のほかのworker。走査のたびに1つずつ進む始めの欄から並ぶ。
    pub(crate) fn victims(&mut self) -> impl Iterator<Item = u32> + use<P> {
        let (k, n) = (self.index, self.run.workers());
        let others = n.saturating_sub(1);
        let start = match others {
            0 => 0,
            _ => self.victim % others,
        };
        self.victim = self.victim.wrapping_add(1);
        (0..others).map(move |i| {
            let other = (start + i) % others;
            if other < k { other } else { other + 1 }
        })
    }

    /// カーネルの欄の関数に届く呼び出しのための`Run`。手がkitを持ち上げていれば、先に席に戻す。カーネルの関数は席に
    /// あるkitしか選ばないので、持ち上げたまま呼べば誤用として断られる (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub(crate) fn run(&mut self) -> &Arc<Run> {
        self.hand.lay();
        &self.run
    }

    /// カーネルの関数を呼ばない読み (方針、数、記録) のための`Run`。手には触れない。
    pub(crate) fn run_bare(&self) -> &Arc<Run> {
        &self.run
    }

    /// forkとjoinの速い道の手。
    pub(crate) fn hand(&mut self) -> &mut Hand<Job> {
        &mut self.hand
    }

    pub(crate) fn ready_len(&self) -> usize {
        self.ready.len()
    }

    /// 準備のできた列の今の通りに残る`left`個の項から、方針が選ぶ項を取る。頭でない選びは`reorders`に数える。通りの項
    /// は列の前にあるので、通りの間に積んだ項は次の通りまで動かない (docs/spec/scheduler.mdの「workerのループ」)。
    pub(crate) fn take_ready(&mut self, left: usize) -> Result<Entry, RunFault> {
        let len = left.min(self.ready.len());
        if len == 0 {
            return Err(RunFault::Internal("a ready pass outlives its queue"));
        }
        let at = self.policy.pick(len);
        if at >= len {
            return Err(RunFault::Internal("the policy picks past the ready pass"));
        }
        if at != 0 {
            self.run.reordered();
        }
        self.ready
            .remove(at)
            .ok_or(RunFault::Internal("a ready pass outlives its queue"))
    }

    /// 項が開くときの予算。タスクの項は方針から引き、ほかの項の予算は切れない。
    pub(crate) fn open_budget(&mut self, entry: bool) {
        self.budget = if entry {
            self.policy.budget().map(|drawn| Budget {
                drawn: drawn.get(),
                left: drawn.get(),
            })
        } else {
            None
        };
    }

    /// 項の予算から操作を1つ使い、予算が切れていれば真を返す。そのとき項は譲るべきである。切れた予算は、次の項が開くま
    /// で切れたままである。`FULL_BUDGET`より短い予算が切れたときは、`reorders`に1つ数える。予算を使う行は、driverを借りる
    /// 前にこれを呼ぶ (docs/spec/scheduler.mdの「操作の予算」)。
    pub fn spend(&mut self) -> bool {
        let Some(budget) = self.budget.as_mut() else {
            return false;
        };
        if budget.left > 0 {
            budget.left -= 1;
            if budget.left > 0 {
                return false;
            }
            if budget.drawn < FULL_BUDGET {
                self.run.reordered();
            }
        }
        true
    }

    /// 受け箱の手順。受け箱を取り (`receive`)、それが再開するタスクを準備のできた列に積む。知らせと、項が積んだmailの
    /// 項は、その前の集めがもう取っていることがある (`collect`)。
    ///
    /// # Safety
    /// `ctx`はこのworkerのスレッドの`Ctx`で、`Exec::with`が貸したものである (docs/spec/scheduler.mdの「信頼の一覧」の
    /// SM-5)。
    pub(crate) unsafe fn take_inbox<M: Mode>(&mut self, ctx: &mut Ctx<M>) -> Result<(), RunFault> {
        let mut out = Vec::new();
        // SAFETY: この関数の`# Safety`による。
        unsafe { self.receive(ctx, &mut out) }?;
        for run in out {
            self.schedule(run);
        }
        self.run.ring_hosts(self.index);
        Ok(())
    }

    /// 受け箱を取る。`NOTICE`を下ろし、このworkerの知らせを取って届いた順に1つの登録表の区間で処理し、このworkerが
    /// 取ってよいmailの項を処理する。それらが再開する仕事は`out`に積む。`take_inbox`と`collect`が使う。
    ///
    /// # Safety
    /// `take_inbox`と同じ。
    unsafe fn receive<M: Mode>(
        &mut self,
        ctx: &mut Ctx<M>,
        out: &mut Vec<Runnable>,
    ) -> Result<(), RunFault> {
        self.control.take_notice(self.index as usize);
        self.owes_mail = false;
        // 集めは項と項の間にあり、手は持ち上げていても段を持たない。カーネルは席のkitを選ぶので、先に戻す
        self.hand.lay();
        let notices = self.run.take_notices(self.index)?;
        let mut hosting = self.hosting()?;
        // SAFETY: `Here`は`cells`の関数にだけ渡す (SM-7)。
        let here = unsafe { self.here() };
        if !notices.is_empty() {
            let mut work = IoWork::default();
            // ほかのworkerのタスクの操作を受けたhostは、それを出すdriverを要る時に作る
            let mut hosted = false;
            {
                let mut registry = rank::registry(self.shared());
                let mut woken = Vec::new();
                for notice in notices {
                    match notice {
                        Notice::Wake(w) => woken.push(w),
                        Notice::Cancel(cell) => {
                            registry.unpark(cell, &here, &mut woken, &mut work)?
                        }
                        Notice::Place {
                            cell,
                            worker,
                            closure,
                        } => {
                            // 置く知らせより前に取った起こしは、届いた順に、タスクが始まる前に動く
                            registry.route(&mut woken, &here, out)?;
                            registry.placed(cell, worker, self.index)?;
                            out.push(Runnable::Start {
                                cell,
                                worker,
                                closure: closure.into_word(),
                            });
                        }
                        // joinは値を項の中で取るので、ここの`Joined`は、joinせずに戻った項が残したものである。その語
                        // は、失敗したrunとともに触れずに落とす
                        Notice::Joined { .. } => {
                            return Err(RunFault::Internal("a joined notice reaches the loop"));
                        }
                        Notice::Submit(op) => {
                            hosted = true;
                            registry.take_submit(op, self.index, &mut work)?;
                        }
                        Notice::CancelIo(op) => {
                            hosted = true;
                            registry.cancel_hosted(op, self.index, &mut work)?;
                        }
                        Notice::Completion(op) => {
                            let woke =
                                // SAFETY: C1はこの関数の`# Safety`による。C3は`sequence::run`の`# Safety`による。
                                // `Here`は`cells`の関数にだけ渡す (SM-7)。
                                unsafe { registry.take_completion(ctx, op, &here, &mut work) }?;
                            woken.extend(woke);
                        }
                    }
                }
                registry.route(&mut woken, &here, out)?;
            }
            if hosted {
                self.at(Point::Shell(ShellPoint::Submit));
            }
            let driver = hosting.driver(&self.run, self.index, hosted)?;
            // SAFETY: C1はこの関数の`# Safety`による。C3とC4は`sequence::run`の`# Safety`による。`Here`は`cells`の
            // 関数にだけ渡す (SM-7)。
            rank::cells(|| unsafe {
                cells::run_io(self.shared(), &here, ctx, driver, &mut work, out)
            })?;
        }
        let driver = hosting.driver(&self.run, self.index, false)?;
        // SAFETY: C1はこの関数の`# Safety`による。C3とC4は`sequence::run`の`# Safety`による。`Here`は`cells`の関数に
        // だけ渡す (SM-7)。
        rank::cells(|| unsafe { cells::drain(self.shared(), &here, ctx, driver, out) })?;
        Ok(())
    }

    /// ループの`Look`と、driverの待ちの後の集め。`look`なら、まずOSを1回見る (`look_at_os`)。次に、受け箱に知らせが
    /// あるか、`look`でmailを見る借りがあってmailに項があれば、受け箱を取る (`receive`)。完了を当てるのはその後である。
    /// だから、操作を完了させる出来事より前に送った取り消しは、このworkerのタスクが通りの中で積んだものも、ほかの
    /// workerが知らせで送ったものも、その完了より先に取る。それから完了を記録に置き、自分が持ち主の記録は当てて、再開
    /// する仕事を準備のできた列に積む。ほかのworkerが持ち主の記録は、その持ち主へ`Completion`を送る。最後に、この
    /// workerが落としたハンドルを閉じさせるhostを起こす (docs/spec/scheduler.mdの「workerのループ」、「I/Oの受け持ち」)。
    ///
    /// # Safety
    /// `take_inbox`と同じ。
    pub(crate) unsafe fn collect<M: Mode>(
        &mut self,
        ctx: &mut Ctx<M>,
        look: bool,
    ) -> Result<(), RunFault> {
        let k = self.index;
        let mut out = Vec::new();
        // 完了を当てる前に受け箱を取る。mailの旗は、借りがある間だけ読む (docs/spec/scheduler.mdの「workerのループ」)
        if look {
            self.look_at_os()?;
        }
        if self.run.has_notices(k) || (look && self.owes_mail && self.shared().mail.pending()) {
            // SAFETY: この関数の`# Safety`による。
            unsafe { self.receive(ctx, &mut out) }?;
        }
        // SAFETY: この関数の`# Safety`による。
        if unsafe { self.complete(ctx, &mut out) }? {
            self.opened_item();
        }
        self.expire(&mut out)?;
        for run in out {
            self.schedule(run);
        }
        // driverのないworkerも、ほかのhostのbinにハンドルを落とすことがある
        self.run.ring_hosts(k);
        Ok(())
    }

    /// このworkerがdriverを持ち、それに出した操作があれば、今を期限にOSを1回見る。`completions`はOSを見ない。
    fn look_at_os(&self) -> Result<(), RunFault> {
        let k = self.index;
        let mut hosting = self.hosting()?;
        if hosting.driver(&self.run, k, false)?.is_none() || hosting.hosted(&self.run, k) == 0 {
            return Ok(());
        }
        let (driver, _) = hosting
            .completing()
            .ok_or(RunFault::Internal("a worker without a driver"))?;
        // 今以前の期限なので待たない
        let now = floor_ms(self.run.clock().now(Some(&*driver))?);
        driver
            .wait(Some(now))
            .map_err(|e| RunFault::Driver(e.to_string()))?;
        Ok(())
    }

    /// `collect`のdriverの側。このworkerがdriverを持ち、それに出した操作があるか、binにハンドルが落ちていれば、完了を
    /// 記録に置き、再開する仕事を`out`に積んで真を返す。OSは見ない (`look_at_os`)。
    ///
    /// # Safety
    /// `take_inbox`と同じ。
    unsafe fn complete<M: Mode>(
        &self,
        ctx: &mut Ctx<M>,
        out: &mut Vec<Runnable>,
    ) -> Result<bool, RunFault> {
        let k = self.index;
        let mut hosting = self.hosting()?;
        if hosting.driver(&self.run, k, false)?.is_none() {
            return Ok(false);
        }
        let closing = self.run.bin(k).is_some_and(|bin| bin.take_dropped());
        let submitted = hosting.hosted(&self.run, k);
        if submitted == 0 && !closing {
            return Ok(false);
        }
        let (driver, completed) = hosting
            .completing()
            .ok_or(RunFault::Internal("a worker without a driver"))?;
        self.at(Point::Shell(ShellPoint::HandBack));
        // SAFETY: `here`は`cells`の関数にだけ渡す (SM-7)。
        let here = unsafe { self.here() };
        // SAFETY: C1はこの関数の`# Safety`による。C3とC4は`sequence::run`の`# Safety`による。
        rank::cells(|| unsafe {
            cells::complete(self.shared(), &here, ctx, driver, completed, out)
        })?;
        Ok(true)
    }

    /// 自分の区画で、期限が切り捨てた今までのタイマーを、期限の順、同じ期限なら登録の順に外す。眠っていたタスクの再開
    /// を`out`に積み、操作の待ちの期限ではdriverに取り消しを頼む。区画にタイマーがなければ時計を読まない。同じ登録表の
    /// 区間で、待ち手の列の今の形を見張りの語に写し、聞く者のいなかったシグナルを読む。予定のシグナルはどの集める地点でも
    /// 満ちうるので、聞く者のいなかったシグナルが止まりになるのはここだけである (docs/spec/scheduler.mdの「時計」
    /// 「シグナルと監視のスレッド」)。
    fn expire(&self, out: &mut Vec<Runnable>) -> Result<(), RunFault> {
        // 時計は登録表の区間の前に読むので、渡されたdriverの`now`は登録表のlockの下で動かない
        let now = match self.own_deadline() {
            Some(_) => Some(self.now_floor()?),
            None => None,
        };
        let mut work = IoWork::default();
        let unheard = {
            // SAFETY: `Here`は`cells`の関数にだけ渡す (SM-7)。
            let here = unsafe { self.here() };
            let mut registry = rank::registry(self.shared());
            if let Some(now) = now {
                let mut woken = Vec::new();
                registry.expire(now, self.index as usize, &here, &mut woken, &mut work)?;
                registry.route(&mut woken, &here, out)?;
            }
            registry.watch(&self.control);
            registry.unheard
        };
        // 取り消しを積むのは、その操作のhostであるこのworkerだけである。ほかのhostへの取り消しは`CancelIo`で送った
        let mut hosting = self.hosting()?;
        work.cancel_on(hosting.driver(&self.run, self.index, false)?)?;
        match unheard {
            0 => Ok(()),
            bits => {
                let stop = unheard_stop(bits);
                // workerはビットを立てる前に止まりを記録する。ビットが起こすほかのworkerはその記録を読むので、記録される
                // のはシグナルを見つけたworkerである
                self.run
                    .record(self.index, Cause::Fault(RunFault::Stopped(stop)));
                raise_unheard(&self.control, bits);
                Err(RunFault::Stopped(stop))
            }
        }
    }

    /// runの終わりの静止。このworkerのdriverを静止させ、返した完了を記録に置き、保留が残ればそれを書く。
    pub(crate) fn quiesce_driver(&self) {
        match self.hosting() {
            Ok(mut hosting) => hosting.quiesce(&self.run, self.index),
            Err(fault) => {
                self.run.keep(self.index);
                self.run.record(self.index, Cause::Fault(fault));
            }
        }
    }

    /// runの終わりに、このworkerのdriverをこのスレッドで落とす。
    pub(crate) fn retire_driver(&self) {
        if let Ok(mut hosting) = self.hosting() {
            hosting.retire();
        }
    }

    /// 項が、このworkerだけが取るmailの項を積むことがあるので、workerにはmailを見る借りができる。
    pub(crate) fn opened_item(&mut self) {
        self.owes_mail = true;
    }

    /// ループの受け箱の事実。止める語`bits`の`NOTICE`、このworkerの受け箱の知らせ、mailを見る借りがある間、つまり項を
    /// 動かした後のmailの項のどれかである (docs/spec/scheduler.mdの「workerのループ」)。
    pub(crate) fn inbox(&self, bits: u32) -> bool {
        bits & Control::NOTICE != 0
            || (self.owes_mail && self.shared().mail.pending())
            || self.run.has_notices(self.index)
    }

    /// `point`を方針に知らせる。lockは持たない (docs/spec/scheduler.mdの「フック」)。
    pub(crate) fn at(&self, point: Point) {
        rank::unlocked();
        self.policy.at(self.index, point);
    }
}

// 核はworkerのスレッドで落ちる。持ち上げたままのkitを席に戻すので、ループの`Leave`の手順の後にkitが席の外に残る
// ことはない (docs/spec/scheduler.mdの「runの終わり」)
impl<P> Drop for WorkerCore<P> {
    fn drop(&mut self) {
        self.hand.lay();
    }
}

/// 項の操作の予算。`drawn`は項が開いたときに引いた予算で、`left`はその残りである。
#[derive(Debug, Clone, Copy)]
struct Budget {
    drawn: u32,
    left: u32,
}

/// 聞く者のいなかったシグナル`bits`の止まり。`INTERRUPT`があれば`Interrupted`、なければ`Terminated`である
/// (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)。
fn unheard_stop(bits: u32) -> Stop {
    if bits & Control::INTERRUPT != 0 {
        Stop::Interrupted
    } else {
        Stop::Terminated
    }
}

/// 聞く者のいなかったシグナル`bits`を、すべてのworkerの止める語に立てる。ほかのworkerも止まり、`eml run`のシグナルの
/// ハンドラは同じ種類の2回目のシグナルでプロセスを終える (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)。
fn raise_unheard(control: &Control, bits: u32) {
    if bits & Control::TERMINATE != 0 {
        control.terminate();
    }
    if bits & Control::INTERRUPT != 0 {
        control.interrupt();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eml_heap::{Control, Limits};
    use eml_io::Clock;

    use super::WorkerCore;
    use crate::driver::RunClock;
    use crate::policy::InOrder;
    use crate::run::{Run, Signs};

    /// ほかのworkerの一覧の走査は、それぞれ前の走査より1つ先のworkerから始まり、どの走査もほかのworkerを1回ずつ訪れる
    /// (docs/spec/scheduler.mdの「仕事の一覧」)。
    #[test]
    fn each_scan_starts_one_worker_further() {
        let control = Arc::new(Control::new(Limits::default()));
        let run = Arc::new(Run::new(control.clone(), 4, RunClock::start(Clock::real())));
        let mut core = WorkerCore::new(1, InOrder, control, run, Arc::new(Signs::new(4)));
        let scans: Vec<Vec<u32>> = (0..4).map(|_| core.victims().collect()).collect();
        assert_eq!(
            scans,
            [vec![0, 2, 3], vec![2, 3, 0], vec![3, 0, 2], vec![0, 2, 3]]
        );
    }
}
