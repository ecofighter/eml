//! runの外のもの: 機械`proto`の外にあり、カーネルが引数として読む事実 (登録表、mail、`NOTICE`、止まり) と時計を、
//! 環境の手順として書く (docs/spec/scheduler.mdの「証明すること」「信頼の一覧」)。環境の手順は機械の遷移でなく、
//! カーネルは行わない。どの手順も、拠りどころにする信頼の一覧の行を名指す。世界の状態`World`は機械の状態と組になり、
//! 組は機械の遷移 (`performs`) か環境の手順 (`env`) で動く (`next`)。`agrees`は、組の到達できるどの状態でも成り立つ
//! (`init_keeps`、`next_keeps`)。機械がいつでも認める`wake`と`send`も組の遷移なので、それを偽にしない。休むworkerが
//! 項を動かさず何も集めないこと (ST-2) と、外からの起こしが行われること (ST-5) は、ここでは手順にしない。前者は
//! 主張の読み方で、後者は進むことの事実だからである。モデルが扱うのは、ENDを下ろす`clear_end`の前までである。
//! `clear_end`は`finish`の中にあり、`finish`は`Joins::join`がほかのすべてのworkerのスレッドをjoinした後に動く
//! (join自身がpanicしたときを除く)。だからその後はどのworkerのスレッドもカーネルを呼ばず、登録表への最後の書き込み
//! (`finish`の`sweep_all`) もその前にある。

#[allow(unused_imports)]
use vstd::prelude::*;

#[allow(unused_imports)]
use crate::idle;
#[allow(unused_imports)]
use crate::proto::{self, Pos, SlotG, VSub, proto::State, proto::Step};
use crate::verdict;

verus! {

/// 世界の状態。`reg`は登録表の事実、`mail`はmailに項があること、`notice`はworker 0の`NOTICE`、`stop`は止めるビットか
/// 記録した止まり、`clock`は時計の値である。ほかは履歴で、主張がそれを読む。
pub ghost struct World {
    pub reg: verdict::Registered,
    pub mail: bool,
    pub notice: bool,
    pub stop: bool,
    pub clock: nat,
    /// worker 0の最後の`Count`から、登録表の事実が変わっていない。
    pub since: bool,
    /// `Slot::lower_holds`が`holds`を下ろし、同じ呼び出しでまだworker 0を起こしていない。
    pub lowering: bool,
    /// 最後の`Own`が`running`を読んだとき (t1) の`since`。
    pub since1: bool,
    /// t1の登録表の事実。
    pub reg1: verdict::Registered,
    /// t1の`holds`。
    pub holds1: bool,
    /// 最後の`own_facts`が判定の手順に渡した位置。
    pub pc_own: verdict::Pc,
    /// 最後の`own_facts`が判定の手順に渡した読み。
    pub seen_own: verdict::Seen,
}

// ---- 環境の手順。機械の状態は変えない ----
/// 登録表の事実が、眠った形にないworkerによって変わる (ST-6)。
pub open spec fn a_worker_moves_the_registry(s: State, w: World, w2: World) -> bool {
    &&& exists|k: nat| k < s.n && !(#[trigger] s.slots[k]).sleeping && !(s.hands[k] is Left)
    &&& w2 == World { reg: w2.reg, since: false, ..w }
}

/// 登録表の事実が、ENDの後に、ループを終えたworkerか呼ぶスレッドの片付けで変わる。`quiesce_driver`の
/// `Registry::quiesced`は進行中の操作を0にし、`finish`の`sweep_all`は登録表を片付ける。カーネルが`leave`に`Left`と
/// 答えなかったworkerも、位置に残ったまま`quiesce_driver`を動かすので、位置は問わない (ST-6)。
pub open spec fn a_worker_after_end_moves_the_registry(s: State, w: World, w2: World) -> bool {
    &&& w.stop
    &&& w2 == World { reg: w2.reg, since: false, ..w }
}

/// 登録表の事実が、`holds`が真の間に変わる。runの外から来るもの (`poke`、ゲートを放すこと、監視のスレッド、プールの
/// スレッド) は登録表の4つの事実を変えないので、この手順に当たる書き手はない。モデルを広く保つために認める (ST-6)。
pub open spec fn the_outside_moves_the_registry(s: State, w: World, w2: World) -> bool {
    &&& s.holds
    &&& w2 == World { reg: w2.reg, since: false, ..w }
}

/// mailと`NOTICE`はいつでも変わる。カーネルはそれを`own_facts`の引数としてだけ読む (ST-1)。
pub open spec fn mail_moves(w: World, w2: World) -> bool {
    w2 == World { mail: w2.mail, notice: w2.notice, ..w }
}

/// 止まりはいつでも立ち、下りない。止めるビットと止まりの記録はrunの始まりから`clear_end`までどれも下りず、runの間は
/// 誰も`Control::clear`も`begin_run`も呼ばない。ENDも`clear_end`まで下りない (ST-1)。`clear_end`の後はモデルの外
/// である。
pub open spec fn stop_rises(w: World, w2: World) -> bool {
    w2 == World { stop: true, ..w }
}

/// 時計の値が変わる。仮想の時計では、worker 0が時計を持つ間 (`hold`から`free`まで) だけである (ST-4)。
pub open spec fn the_clock_moves(s: State, w: World, w2: World) -> bool {
    &&& s.virt ==> proto::holding(s.hands[0])
    &&& w2 == World { clock: w2.clock, ..w }
}

/// 環境の手順のどれか。
pub open spec fn env(s: State, w: World, w2: World) -> bool {
    ||| a_worker_moves_the_registry(s, w, w2)
    ||| a_worker_after_end_moves_the_registry(s, w, w2)
    ||| the_outside_moves_the_registry(s, w, w2)
    ||| mail_moves(w, w2)
    ||| stop_rises(w, w2)
    ||| the_clock_moves(s, w, w2)
}

// ---- 機械の遷移と、それが世界について読むもの ----
/// `own_facts`が判定の手順に渡す読み。`proto`の`own_facts`と同じものである。
pub open spec fn own_seen(o: VSub, mail: bool, notice: bool, stop: bool) -> verdict::Seen {
    verdict::Seen {
        inbox: o->Owned_inbox,
        woken: o->Owned_woken,
        others_running: o->Owned_running,
        mail: mail,
        notice: notice,
        stop: stop,
        holds: o->Owned_holds,
        owed: o->Owned_owed,
        ..verdict::unread()
    }
}

/// 機械の遷移`step`と、それとともに世界に起きること。
///
/// - `registry(r)`: シェルが`Count`の後に読んだ登録表の事実である (ST-1)。それから事実が変わっていなければ、今の事実に
///   等しい。
/// - `own_facts`: mail、`NOTICE`、止まりは、2つの`Own`の呼び出しの間に、worker 0の欄の同じ区間で読む (ST-1)。
///   読んだ後の環境の手順は`own_facts`と入れ替えられるので、読みは`own_facts`の時点の値とする。
/// - `Own`の呼び出しと`Slot::lower_holds`は、どれもworker 0の欄を`&mut Slot`で持ち、`lower_holds`は`holds`を
///   下ろすこととworker 0を起こすことを1つの呼び出しで行う。だから、その間に`Own`の遷移は来ない。これはカーネルの
///   `&mut Slot`の排他で、シェルはその`&mut`を欄の`Mutex`から得る (ST-3)。
/// - 欄を終える遷移 (`ended_sleeping`、`ended_awake`、`sweep`) と`swept_seen`: シェルは、ENDを立ててから最初の
///   `close`を呼ぶ (ST-1)。worker 0の欄を終えることは、起こすことと同じく`lowering`を終える。
pub open spec fn performs(s: State, w: World, s2: State, w2: World, step: Step) -> bool {
    &&& State::next_strong_by(s, s2, step)
    &&& match step {
        Step::count() => w2 == World { since: true, ..w },
        Step::registry(r) => (w.since ==> r == w.reg) && w2 == w,
        Step::own_running() => !w.lowering && w2 == World {
            since1: w.since,
            reg1: w.reg,
            holds1: s.holds,
            ..w
        },
        Step::own_owed() => !w.lowering && w2 == w,
        Step::own_holds() => !w.lowering && w2 == w,
        Step::own_slot() => !w.lowering && w2 == w,
        Step::own_facts(mail, notice, stop) => {
            &&& !w.lowering
            &&& mail == w.mail && notice == w.notice && stop == w.stop
            &&& w2 == World {
                pc_own: s.hands[0]->Verdict_pc,
                seen_own: own_seen(s.hands[0]->Verdict_sub, mail, notice, stop),
                ..w
            }
        },
        Step::lower_holds() => !w.lowering && w2 == World { lowering: s.holds, ..w },
        Step::wake_sleeping(t) => w2 == World { lowering: w.lowering && t != 0, ..w },
        Step::wake_awake(t) => w2 == World { lowering: w.lowering && t != 0, ..w },
        Step::ended_sleeping(t) => w.stop && w2 == World { lowering: w.lowering && t != 0, ..w },
        Step::ended_awake(t) => w.stop && w2 == World { lowering: w.lowering && t != 0, ..w },
        Step::sweep(_) => w.stop && w2 == w,
        Step::swept_seen(_) => w.stop && w2 == w,
        _ => w2 == w,
    }
}

/// 組の最初の状態。世界の欄 (登録表の事実、mail、`NOTICE`、止まり、時計、履歴) はわざと縛らない。どんな値から
/// 始まる実行もモデルに含まれ、主張はそのすべてについて成り立つ。
pub open spec fn init(s: State, w: World) -> bool {
    exists|n: nat, mw: nat, virt: bool| State::initialize(s, n, mw, virt)
}

/// 組の遷移: 機械の遷移か、環境の手順。
pub open spec fn next(s: State, w: World, s2: State, w2: World) -> bool {
    ||| s2 == s && env(s, w, w2)
    ||| exists|step: Step| performs(s, w, s2, w2, step)
}

/// `Own`の1つ目の呼び出しの中か、それが読んだものを持つ。
pub open spec fn owning(h: Pos) -> bool {
    &&& h is Verdict
    &&& h->Verdict_sub is OwnA || h->Verdict_sub is OwnB || h->Verdict_sub is OwnC
        || h->Verdict_sub is Owned
}

/// 組の不変条件のうち、判定の読みについてのもの。登録表の事実が変わったときは、`calm`が落ちたか、worker 0が眠った形にないか、`holds`が真か、
/// それを下ろした呼び出しがまだworker 0を起こしていないか、止まりが立っている。それを判定はt1か`own_facts`で読む。ループを出たworkerが
/// いれば止まりは立っている。
pub open spec fn reads(s: State, w: World) -> bool {
    let h = s.hands[0];
    &&& proto::counted(h) && !w.since ==> !s.calm || !s.slots[0].sleeping || s.holds || w.lowering
        || w.stop
    &&& proto::counted(h) && w.since && h->Verdict_e == verdict::Effect::Own ==> h->Verdict_pc.at
        == verdict::At::Owned(w.reg)
    &&& owning(h) ==> s.hands1[0] is Verdict
    &&& owning(h) && !w.since1 ==> !s.calm1 || !s.slots1[0].sleeping || w.holds1 || w.stop
    &&& owning(h) && w.since1 ==> h->Verdict_pc.at == verdict::At::Owned(w.reg1)
    &&& h is Verdict && (h->Verdict_sub is OwnA || h->Verdict_sub is OwnB) && w.holds1 ==> s.holds
        || s.slots[0].woken || w.lowering
    &&& h is Verdict && h->Verdict_sub is OwnC && w.holds1 ==> h->Verdict_sub->OwnC_holds
        || s.slots[0].woken
    &&& h is Verdict && h->Verdict_sub is Owned && w.holds1 ==> h->Verdict_sub->Owned_holds
        || h->Verdict_sub->Owned_woken
    &&& h is Verdict && h->Verdict_e == verdict::Effect::Deadlock ==> {
        &&& verdict::step_spec(w.pc_own, w.seen_own).1 == verdict::Effect::Deadlock
        &&& s.hands1[0] is Verdict
        &&& !w.since1 ==> !s.calm1 || !s.slots1[0].sleeping || w.holds1
        &&& w.since1 ==> w.pc_own.at == verdict::At::Owned(w.reg1)
        &&& w.holds1 ==> w.seen_own.holds || w.seen_own.woken
    }
    &&& forall|k: nat|
        k < s.n && ((#[trigger] s.hands[k]) is Leaving || s.hands[k] is Left) ==> w.stop
}

// ---- 判定が待つ理由 ----
/// 次の効果が`Wait`か`WaitUntil`である。
pub open spec fn waiting(h: Pos) -> bool {
    &&& h is Verdict
    &&& h->Verdict_e == verdict::Effect::Wait || h->Verdict_e == verdict::Effect::WaitUntil
}

/// 本物の時計で、`Count`がほかのworkerを`running`に読み、判定が`Registry`へ進んだ。
pub open spec fn busy(h: Pos) -> bool {
    h is Verdict && h->Verdict_pc.at is Busy
}

/// worker 0が眠った形にないか、`holds`が立っているか、それを下ろした呼び出しがまだworker 0を起こしていないか、
/// 止まりが立っている。
pub open spec fn stirs(s: State, w: World) -> bool {
    !s.slots[0].sleeping || s.holds || w.lowering || w.stop
}

/// 判定が`holds`を真と読んだ: `Own`の1つ目の呼び出しの中かその読みを持つか、`calm`の間にその読みで決めた待ちに
/// いる。
pub open spec fn read_holds(s: State, w: World) -> bool {
    let h = s.hands[0];
    ||| h is Verdict && h->Verdict_sub is OwnC && h->Verdict_sub->OwnC_holds
    ||| h is Verdict && h->Verdict_sub is Owned && h->Verdict_sub->Owned_holds
    ||| waiting(h) && s.calm && w.seen_own.holds
}

/// 組の不変条件のうち、判定の待ちの理由についてのもの。`Count`がほかのworkerを読んだ待ちでは`calm`は偽で、
/// `calm`の間の待ちは、最後の`own_facts`の読みが決めたものである。その`Count`から登録表の事実が変わっていなければ、
/// 読んだ事実は今の事実で、変わっていれば、worker 0が起きているか、`holds`かその下ろしか止まりがある。`holds`を
/// 真と読んだなら、`holds`はまだ立っているか、下ろした呼び出しがworker 0を起こす。ループを出たworkerがいれば止まりは
/// 立っていて、worker 0は眠った形にない。
pub open spec fn why(s: State, w: World) -> bool {
    let h = s.hands[0];
    &&& busy(h) ==> !s.calm
    &&& owning(h) && !w.since ==> !s.calm || stirs(s, w)
    &&& owning(h) && w.since ==> h->Verdict_pc.at == verdict::At::Owned(w.reg)
    &&& read_holds(s, w) ==> s.holds || w.lowering || !s.slots[0].sleeping
    &&& waiting(h) && s.calm ==> {
        &&& w.pc_own.at is Owned
        &&& verdict::step_spec(w.pc_own, w.seen_own) == (h->Verdict_pc, h->Verdict_e)
        &&& !w.since ==> stirs(s, w)
        &&& w.since ==> w.pc_own.at == verdict::At::Owned(w.reg)
    }
    &&& s.gone ==> w.stop
}

/// 世界と機械の組の不変条件。
pub open spec fn agrees(s: State, w: World) -> bool {
    &&& reads(s, w)
    &&& why(s, w)
}

/// 組の最初の状態は不変条件を満たす。
pub proof fn init_keeps(s: State, w: World)
    requires
        init(s, w),
    ensures
        agrees(s, w),
{
    let (n, mw, virt) = choose|n: nat, mw: nat, virt: bool| State::initialize(s, n, mw, virt);
    proto::fill_is(n, Pos::Work);
}

/// 環境の手順は不変条件を保つ。
pub proof fn env_keeps(s: State, w: World, w2: World)
    requires
        s.calm_means(),
        reads(s, w),
        env(s, w, w2),
    ensures
        reads(s, w2),
{
    if a_worker_moves_the_registry(s, w, w2) {
        a_worker_keeps(s, w, w2);
    } else if a_worker_after_end_moves_the_registry(s, w, w2) || the_outside_moves_the_registry(
        s,
        w,
        w2,
    ) {
        registry_moved(s, w, w2);
    } else {
        quiet_keeps(s, w, w2);
    }
}

/// 眠った形にないworkerがworker 0のほかのworkerなら、`calm`は落ちている。
proof fn a_worker_keeps(s: State, w: World, w2: World)
    requires
        s.calm_means(),
        reads(s, w),
        a_worker_moves_the_registry(s, w, w2),
    ensures
        reads(s, w2),
{
    let k = choose|k: nat| k < s.n && !(#[trigger] s.slots[k]).sleeping && !(s.hands[k] is Left);
    if k != 0 {
        assert(!s.calm);
    }
    registry_moved(s, w, w2);
}

/// mail、`NOTICE`、止まり、時計の手順は、`reads`の読むものを変えないか、止まりを立てるだけである。
proof fn quiet_keeps(s: State, w: World, w2: World)
    requires
        reads(s, w),
        mail_moves(w, w2) || stop_rises(w, w2) || the_clock_moves(s, w, w2),
    ensures
        reads(s, w2),
{
}

/// 登録表の事実が変わっても、判定が`Count`の後にいて、そのことを`calm`、worker 0の眠った形、`holds`、`lowering`か
/// 止まりのどれかが示すなら、不変条件は保たれる。
proof fn registry_moved(s: State, w: World, w2: World)
    requires
        reads(s, w),
        w2 == (World { reg: w2.reg, since: false, ..w }),
        proto::counted(s.hands[0]) ==> !s.calm || !s.slots[0].sleeping || s.holds || w.lowering
            || w.stop,
    ensures
        reads(s, w2),
{
}

/// `reads`がworker 0の位置について読む位置。worker 0の位置がこれでなければ、`reads`のworker 0についての条件は何も
/// 求めない。
pub open spec fn read(h: Pos) -> bool {
    proto::counted(h) || owning(h) || (h is Verdict && h->Verdict_e == verdict::Effect::Deadlock)
}

/// `reads`について何も変えない遷移。worker 0の読まれる位置は同じままで、`calm`は上がらず、worker 0は眠った形に
/// 戻らず、`woken`と`holds`は下りず、t1の記録は同じである。新たにループを出るworkerは、止まりが立っていなければ
/// いない。
pub open spec fn frames(s: State, s2: State, stop: bool) -> bool {
    &&& s2.n == s.n
    &&& read(s2.hands[0]) ==> {
        &&& s2.hands[0] == s.hands[0]
        &&& s2.calm ==> s.calm
        &&& s2.slots[0].sleeping ==> s.slots[0].sleeping
        &&& s.slots[0].woken ==> s2.slots[0].woken
        &&& s.holds ==> s2.holds
        &&& s2.calm1 == s.calm1
        &&& s2.slots1 == s.slots1
        &&& s2.hands1 == s.hands1
    }
    &&& forall|k: nat|
        k < s.n && ((#[trigger] s2.hands[k]) is Leaving || s2.hands[k] is Left) ==> stop
            || s.hands[k] is Leaving || s.hands[k] is Left
}

pub proof fn frame_keeps(s: State, w: World, s2: State)
    requires
        reads(s, w),
        frames(s, s2, w.stop),
    ensures
        reads(s2, w),
{
}

/// 判定の`count`から`own_facts`までの遷移、`lower_holds`、`wake`のほかの遷移は、`reads`について何も変えない。
/// 1つの問いで全部の遷移を場合分けすると、解く側の費用がほかの宣言に引きずられて倍ほどに揺れるので、遷移の組ごとの
/// 補題に分ける。
pub proof fn the_rest_frames(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        !(step is count || step is lists_visit || step is lists_end || step is registry
            || step is own_running || step is own_owed || step is own_holds || step is own_slot
            || step is own_facts || step is lower_holds || step is wake_sleeping
            || step is wake_awake || step is ended_sleeping || step is ended_awake),
    ensures
        frames(s, s2, w.stop),
{
    if step is send_sleeping || step is send_awake || step is send_joined_sleeping
        || step is send_joined_awake || step is drain || step is join_begin || step is join_stop
        || step is join_take {
        the_rest_frames_sends(s, w, s2, w2, step);
    } else if step is push || step is probe || step is take || step is enlist || step is delist
        || step is roam || step is unroam {
        the_rest_frames_lists(s, w, s2, w2, step);
    } else if step is inc_sleepers || step is dec_sleepers || step is inc_searching
        || step is dec_searching || step is pass_on || step is carry_wake_sleeping
        || step is carry_wake_awake {
        the_rest_frames_counts(s, w, s2, w2, step);
    } else if step is scan_take || step is scan_take_join || step is scan_miss || step is foreign
        || step is foreign_join || step is scan_end {
        the_rest_frames_scans(s, w, s2, w2, step);
    } else if step is park_refuse || step is park_begin || step is park_dec || step is park_undo
        || step is park_zero {
        the_rest_frames_parks(s, w, s2, w2, step);
    } else if step is wake_zero_lower || step is sleep_exit || step is self_wake
        || step is zero_woke_sleeping || step is zero_woke_awake || step is rise_self {
        the_rest_frames_rises(s, w, s2, w2, step);
    } else if step is pass || step is rest || step is after_wait || step is hold || step is free
        || step is end_sleeping || step is end_awake || step is raise_holds {
        the_rest_frames_verdicts(s, w, s2, w2, step);
    } else if step is sweep || step is swept_seen || step is leave {
        the_rest_frames_leaves(s, w, s2, w2, step);
    } else {
        reveal(State::next_strong_by);
    }
}

proof fn the_rest_frames_sends(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is send_sleeping || step is send_awake || step is send_joined_sleeping
            || step is send_joined_awake || step is drain || step is join_begin || step is join_stop
            || step is join_take,
    ensures
        frames(s, s2, w.stop),
{
    reveal(State::next_strong_by);
    match step {
        Step::send_sleeping(_) => {},
        Step::send_awake(_) => {},
        Step::send_joined_sleeping(_, _, _) => {},
        Step::send_joined_awake(_, _, _) => {},
        Step::drain(_) => {},
        Step::join_begin(_, _) => {},
        Step::join_stop(_) => {},
        Step::join_take(_, _, _) => {},
        _ => {},
    }
}

proof fn the_rest_frames_lists(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is push || step is probe || step is take || step is enlist || step is delist
            || step is roam || step is unroam,
    ensures
        frames(s, s2, w.stop),
{
    reveal(State::next_strong_by);
    match step {
        Step::push(_, _) => {},
        Step::probe(_) => {},
        Step::take(_, _) => {},
        Step::enlist(_) => {},
        Step::delist(_, _) => {},
        Step::roam(_) => {},
        Step::unroam(_) => {},
        _ => {},
    }
}

proof fn the_rest_frames_counts(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is inc_sleepers || step is dec_sleepers || step is inc_searching
            || step is dec_searching || step is pass_on || step is carry_wake_sleeping
            || step is carry_wake_awake,
    ensures
        frames(s, s2, w.stop),
{
    reveal(State::next_strong_by);
    match step {
        Step::inc_sleepers(_) => {},
        Step::dec_sleepers(_) => {},
        Step::inc_searching(_) => {},
        Step::dec_searching(_) => {},
        Step::pass_on(_) => {},
        Step::carry_wake_sleeping(_, _) => {},
        Step::carry_wake_awake(_, _) => {},
        _ => {},
    }
}

proof fn the_rest_frames_scans(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is scan_take || step is scan_take_join || step is scan_miss || step is foreign
            || step is foreign_join || step is scan_end,
    ensures
        frames(s, s2, w.stop),
{
    reveal(State::next_strong_by);
    match step {
        Step::scan_take(_, _) => {},
        Step::scan_take_join(_, _, _) => {},
        Step::scan_miss(_, _) => {},
        Step::foreign(_, _) => {},
        Step::foreign_join(_, _, _) => {},
        Step::scan_end(_) => {},
        _ => {},
    }
}

proof fn the_rest_frames_parks(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is park_refuse || step is park_begin || step is park_dec || step is park_undo
            || step is park_zero,
    ensures
        frames(s, s2, w.stop),
{
    reveal(State::next_strong_by);
    match step {
        Step::park_refuse(_) => {},
        Step::park_begin(_) => {},
        Step::park_dec(_) => {},
        Step::park_undo(_) => {},
        Step::park_zero() => {},
        _ => {},
    }
}

proof fn the_rest_frames_rises(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is wake_zero_lower || step is sleep_exit || step is self_wake
            || step is zero_woke_sleeping || step is zero_woke_awake || step is rise_self,
    ensures
        frames(s, s2, w.stop),
{
    reveal(State::next_strong_by);
    match step {
        Step::wake_zero_lower(_) => {},
        Step::sleep_exit(_) => {},
        Step::self_wake(_) => {},
        Step::zero_woke_sleeping() => {},
        Step::zero_woke_awake() => {},
        Step::rise_self(_) => {},
        _ => {},
    }
}

proof fn the_rest_frames_verdicts(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is pass || step is rest || step is after_wait || step is hold || step is free
            || step is end_sleeping || step is end_awake || step is raise_holds,
    ensures
        frames(s, s2, w.stop),
{
    reveal(State::next_strong_by);
    match step {
        Step::pass(_) => {},
        Step::rest() => {},
        Step::after_wait(_) => {},
        Step::hold() => {},
        Step::free() => {},
        Step::end_sleeping() => {},
        Step::end_awake() => {},
        Step::raise_holds() => {},
        _ => {},
    }
}

proof fn the_rest_frames_leaves(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is sweep || step is swept_seen || step is leave,
    ensures
        frames(s, s2, w.stop),
{
    reveal(State::next_strong_by);
    match step {
        Step::sweep(_) => {},
        Step::swept_seen(_) => {},
        Step::leave(_) => {},
        _ => {},
    }
}

/// `Count`は`since`を立てる。判定を`Own`の後の決めることで終えるのは`Owned`からの手順だけである。
proof fn count_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        performs(s, w, s2, w2, step),
        step is count,
    ensures
        reads(s2, w2),
{
    reveal(State::next_strong_by);
    let h = s.hands[0];
    let pc = if h is Verdict {
        h->Verdict_pc
    } else {
        proto::start(s.virt).0
    };
    verdict::only_owned_decides(
        pc,
        verdict::Seen { others_running: s.running != 0, ..verdict::unread() },
    );
}

/// `Lists`の読みはworker 0を`Count`の後に置いたままにする。
proof fn lists_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        performs(s, w, s2, w2, step),
        step is lists_visit || step is lists_end,
    ensures
        reads(s2, w2),
{
    reveal(State::next_strong_by);
    let h = s.hands[0];
    if step is lists_end {
        verdict::only_owned_decides(
            h->Verdict_pc,
            verdict::Seen { listed: proto::lists_any(h->Verdict_sub), ..verdict::unread() },
        );
    }
}

/// `Registry`は、`since`の間は今の登録表の事実を位置に記す。
proof fn registry_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        performs(s, w, s2, w2, step),
        step is registry,
    ensures
        reads(s2, w2),
{
    reveal(State::next_strong_by);
    let h = s.hands[0];
    let r = step->registry_0;
    verdict::only_owned_decides(
        h->Verdict_pc,
        verdict::Seen {
            timer: r.timer,
            ops: r.ops,
            signal_waiters: r.signal_waiters,
            root: r.root,
            ..verdict::unread()
        },
    );
}

/// `Own`の遷移はt1の記録を書き、`holds`と`woken`の読みを運ぶ。証明の費用を抑えるため、遷移ごとの補題に分ける。
proof fn own_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        performs(s, w, s2, w2, step),
        step is own_running || step is own_owed || step is own_holds || step is own_slot
            || step is own_facts,
    ensures
        reads(s2, w2),
{
    if step is own_running {
        own_running_keeps(s, w, s2, w2, step);
    } else if step is own_owed {
        own_owed_keeps(s, w, s2, w2, step);
    } else if step is own_holds {
        own_holds_keeps(s, w, s2, w2, step);
    } else if step is own_slot {
        own_slot_keeps(s, w, s2, w2, step);
    } else {
        own_facts_keeps(s, w, s2, w2, step);
    }
}

proof fn own_running_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        performs(s, w, s2, w2, step),
        step is own_running,
    ensures
        reads(s2, w2),
{
    reveal(State::next_strong_by);
}

proof fn own_owed_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        performs(s, w, s2, w2, step),
        step is own_owed,
    ensures
        reads(s2, w2),
{
    reveal(State::next_strong_by);
}

proof fn own_holds_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        performs(s, w, s2, w2, step),
        step is own_holds,
    ensures
        reads(s2, w2),
{
    reveal(State::next_strong_by);
}

proof fn own_slot_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        performs(s, w, s2, w2, step),
        step is own_slot,
    ensures
        reads(s2, w2),
{
    reveal(State::next_strong_by);
}

proof fn own_facts_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        performs(s, w, s2, w2, step),
        step is own_facts,
    ensures
        reads(s2, w2),
{
    reveal(State::next_strong_by);
}

/// `holds`を下ろすこと。下ろした呼び出しは、`holds`が立っていたなら同じ区間でworker 0を起こす。
proof fn lower_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        reads(s, w),
        performs(s, w, s2, w2, step),
        step is lower_holds,
    ensures
        reads(s2, w2),
{
    reveal(State::next_strong_by);
}

/// worker 0の起こしは、`lowering`の待つ起こしである。
proof fn unlowered(s: State, w: World)
    requires
        reads(s, w),
        !s.slots[0].sleeping,
        s.slots[0].woken,
    ensures
        reads(s, World { lowering: false, ..w }),
{
}

/// 欄`t`の起こしは`reads`について何も変えない。`lowering`を下ろすのは欄0の起こしで、それはworker 0を起こす。
proof fn wake_keeps(s: State, w: World, s2: State, t: nat)
    requires
        reads(s, w),
        State::next_strong_by(s, s2, Step::wake_sleeping(t)) || State::next_strong_by(
            s,
            s2,
            Step::wake_awake(t),
        ) || State::next_strong_by(s, s2, Step::ended_sleeping(t)) || State::next_strong_by(
            s,
            s2,
            Step::ended_awake(t),
        ),
    ensures
        reads(s2, World { lowering: w.lowering && t != 0, ..w }),
{
    reveal(State::next_strong_by);
    assert(frames(s, s2, w.stop));
    frame_keeps(s, w, s2);
    if t == 0 {
        unlowered(s2, w);
    } else {
        assert(World { lowering: w.lowering && t != 0, ..w } == w);
    }
}

/// 機械の遷移は不変条件を保つ。
pub proof fn performs_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        performs(s, w, s2, w2, step),
    ensures
        reads(s2, w2),
{
    if step is count {
        count_keeps(s, w, s2, w2, step);
    } else if step is lists_visit || step is lists_end {
        lists_keeps(s, w, s2, w2, step);
    } else if step is registry {
        registry_keeps(s, w, s2, w2, step);
    } else if step is own_running || step is own_owed || step is own_holds || step is own_slot
        || step is own_facts {
        own_keeps(s, w, s2, w2, step);
    } else if step is lower_holds {
        lower_keeps(s, w, s2, w2, step);
    } else if step is wake_sleeping {
        wake_keeps(s, w, s2, step->wake_sleeping_0);
    } else if step is wake_awake {
        wake_keeps(s, w, s2, step->wake_awake_0);
    } else if step is ended_sleeping {
        wake_keeps(s, w, s2, step->ended_sleeping_0);
    } else if step is ended_awake {
        wake_keeps(s, w, s2, step->ended_awake_0);
    } else {
        the_rest_frames(s, w, s2, w2, step);
        frame_keeps(s, w, s2);
        unmoved(s, w, s2, w2, step);
    }
}

/// 判定の読みについての特別な遷移のほかは、遷移は世界を変えない。
proof fn unmoved(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        performs(s, w, s2, w2, step),
        !(step is count || step is registry || step is own_running || step is own_owed
            || step is own_holds || step is own_slot || step is own_facts || step is lower_holds
            || step is wake_sleeping || step is wake_awake || step is ended_sleeping
            || step is ended_awake),
    ensures
        w2 == w,
{
}

/// 判定の待ちの理由について何も変えない遷移。worker 0の待ちの位置、`Own`の中の位置、`Busy`は同じままで、
/// `calm`は上がらず、`holds`は下りず、眠った形になるworkerはなく、新たにループを出るworkerもいない。
pub open spec fn frames2(s: State, s2: State) -> bool {
    &&& s2.n == s.n
    &&& owning(s2.hands[0]) || waiting(s2.hands[0]) || busy(s2.hands[0]) ==> s2.hands[0]
        == s.hands[0]
    &&& s2.calm ==> s.calm
    &&& s.holds ==> s2.holds
    &&& s2.gone == s.gone
    &&& forall|k: nat| k < s.n && (#[trigger] s2.slots[k]).sleeping ==> s.slots[k].sleeping
}

pub proof fn frame2_keeps(s: State, w: World, s2: State)
    requires
        s.n >= 1,
        why(s, w),
        frames2(s, s2),
    ensures
        why(s2, w),
{
    assert(s2.slots[0].sleeping ==> s.slots[0].sleeping);
}

/// 判定の`count`、`registry`、`Own`の遷移、`holds`、`wake`、ループを出ること、`Park`のほかの遷移は、判定の待ちの
/// 理由について何も変えない。`the_rest_frames`と同じく、遷移の組ごとの補題に分ける。
pub proof fn the_rest_frames2(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        !(step is count || step is registry || step is own_running || step is own_owed
            || step is own_holds || step is own_slot || step is own_facts || step is lower_holds
            || step is wake_sleeping || step is wake_awake || step is ended_sleeping
            || step is ended_awake || step is leave || step is park_begin || step is park_zero),
    ensures
        frames2(s, s2),
{
    if step is send_sleeping || step is send_awake || step is send_joined_sleeping
        || step is send_joined_awake || step is drain || step is join_begin || step is join_stop
        || step is join_take {
        the_rest_frames2_sends(s, w, s2, w2, step);
    } else if step is push || step is probe || step is take || step is enlist || step is delist
        || step is roam || step is unroam {
        the_rest_frames2_lists(s, w, s2, w2, step);
    } else if step is inc_sleepers || step is dec_sleepers || step is inc_searching
        || step is dec_searching || step is pass_on || step is carry_wake_sleeping
        || step is carry_wake_awake {
        the_rest_frames2_counts(s, w, s2, w2, step);
    } else if step is scan_take || step is scan_take_join || step is scan_miss || step is foreign
        || step is foreign_join || step is scan_end {
        the_rest_frames2_scans(s, w, s2, w2, step);
    } else if step is park_refuse || step is park_dec || step is park_undo
        || step is wake_zero_lower || step is sleep_exit || step is self_wake
        || step is zero_woke_sleeping || step is zero_woke_awake || step is rise_self {
        the_rest_frames2_parks(s, w, s2, w2, step);
    } else if step is pass || step is lists_visit || step is lists_end || step is rest
        || step is after_wait || step is hold || step is free || step is end_sleeping
        || step is end_awake || step is raise_holds {
        the_rest_frames2_verdicts(s, w, s2, w2, step);
    } else {
        reveal(State::next_strong_by);
    }
}

proof fn the_rest_frames2_sends(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is send_sleeping || step is send_awake || step is send_joined_sleeping
            || step is send_joined_awake || step is drain || step is join_begin || step is join_stop
            || step is join_take,
    ensures
        frames2(s, s2),
{
    reveal(State::next_strong_by);
    match step {
        Step::send_sleeping(_) => {},
        Step::send_awake(_) => {},
        Step::send_joined_sleeping(_, _, _) => {},
        Step::send_joined_awake(_, _, _) => {},
        Step::drain(_) => {},
        Step::join_begin(_, _) => {},
        Step::join_stop(_) => {},
        Step::join_take(_, _, _) => {},
        _ => {},
    }
}

proof fn the_rest_frames2_lists(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is push || step is probe || step is take || step is enlist || step is delist
            || step is roam || step is unroam,
    ensures
        frames2(s, s2),
{
    reveal(State::next_strong_by);
    match step {
        Step::push(_, _) => {},
        Step::probe(_) => {},
        Step::take(_, _) => {},
        Step::enlist(_) => {},
        Step::delist(_, _) => {},
        Step::roam(_) => {},
        Step::unroam(_) => {},
        _ => {},
    }
}

proof fn the_rest_frames2_counts(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is inc_sleepers || step is dec_sleepers || step is inc_searching
            || step is dec_searching || step is pass_on || step is carry_wake_sleeping
            || step is carry_wake_awake,
    ensures
        frames2(s, s2),
{
    reveal(State::next_strong_by);
    match step {
        Step::inc_sleepers(_) => {},
        Step::dec_sleepers(_) => {},
        Step::inc_searching(_) => {},
        Step::dec_searching(_) => {},
        Step::pass_on(_) => {},
        Step::carry_wake_sleeping(_, _) => {},
        Step::carry_wake_awake(_, _) => {},
        _ => {},
    }
}

proof fn the_rest_frames2_scans(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is scan_take || step is scan_take_join || step is scan_miss || step is foreign
            || step is foreign_join || step is scan_end,
    ensures
        frames2(s, s2),
{
    reveal(State::next_strong_by);
    match step {
        Step::scan_take(_, _) => {},
        Step::scan_take_join(_, _, _) => {},
        Step::scan_miss(_, _) => {},
        Step::foreign(_, _) => {},
        Step::foreign_join(_, _, _) => {},
        Step::scan_end(_) => {},
        _ => {},
    }
}

proof fn the_rest_frames2_parks(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is park_refuse || step is park_dec || step is park_undo || step is wake_zero_lower
            || step is sleep_exit || step is self_wake || step is zero_woke_sleeping
            || step is zero_woke_awake || step is rise_self,
    ensures
        frames2(s, s2),
{
    reveal(State::next_strong_by);
    match step {
        Step::park_refuse(_) => {},
        Step::park_dec(_) => {},
        Step::park_undo(_) => {},
        Step::wake_zero_lower(_) => {},
        Step::sleep_exit(_) => {},
        Step::self_wake(_) => {},
        Step::zero_woke_sleeping() => {},
        Step::zero_woke_awake() => {},
        Step::rise_self(_) => {},
        _ => {},
    }
}

proof fn the_rest_frames2_verdicts(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        step is pass || step is lists_visit || step is lists_end || step is rest
            || step is after_wait || step is hold || step is free || step is end_sleeping
            || step is end_awake || step is raise_holds,
    ensures
        frames2(s, s2),
{
    reveal(State::next_strong_by);
    match step {
        Step::pass(_) => {},
        Step::lists_visit(_) => {},
        Step::lists_end() => {},
        Step::rest() => {},
        Step::after_wait(_) => {},
        Step::hold() => {},
        Step::free() => {},
        Step::end_sleeping() => {},
        Step::end_awake() => {},
        Step::raise_holds() => {},
        _ => {},
    }
}

/// `Count`はほかのworkerを`running`に読んだときだけ`Busy`か`Wait`に進み、そのとき`calm`を下ろす。
proof fn count_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        why(s, w),
        performs(s, w, s2, w2, step),
        step is count,
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
}

/// `Busy`の`Registry`は`calm`でない待ちに進む。
proof fn registry_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        why(s, w),
        performs(s, w, s2, w2, step),
        step is registry,
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
}

/// `Own`の遷移は、`Count`からの登録表の事実と`holds`の読みを運び、`own_facts`は決めた待ちの読みを記す。証明の費用を
/// 抑えるため、遷移ごとの補題に分ける。
proof fn own_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, step),
        step is own_running || step is own_owed || step is own_holds || step is own_slot
            || step is own_facts,
    ensures
        why(s2, w2),
{
    if step is own_running {
        own_running_why(s, w, s2, w2, step);
    } else if step is own_owed {
        own_owed_why(s, w, s2, w2, step);
    } else if step is own_holds {
        own_holds_why(s, w, s2, w2, step);
    } else if step is own_slot {
        own_slot_why(s, w, s2, w2, step);
    } else {
        own_facts_why(s, w, s2, w2, step);
    }
}

proof fn own_running_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, step),
        step is own_running,
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
}

proof fn own_owed_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, step),
        step is own_owed,
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
}

proof fn own_holds_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, step),
        step is own_holds,
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
}

proof fn own_slot_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, step),
        step is own_slot,
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
}

proof fn own_facts_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, step),
        step is own_facts,
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
}

/// `holds`を下ろすと、その呼び出しがworker 0を起こすまで`lowering`が立つ。
proof fn lower_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        why(s, w),
        performs(s, w, s2, w2, step),
        step is lower_holds,
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
}

/// 起こしは眠った形を終えるだけで、`lowering`を下ろすのはworker 0の起こしである。証明の費用を抑えるため、遷移ごとの
/// 補題に分ける。
proof fn wake_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        s.n >= 1,
        why(s, w),
        performs(s, w, s2, w2, step),
        step is wake_sleeping || step is wake_awake,
    ensures
        why(s2, w2),
{
    if step is wake_sleeping {
        wake_sleeping_why(s, w, s2, w2, step->wake_sleeping_0);
    } else {
        wake_awake_why(s, w, s2, w2, step->wake_awake_0);
    }
}

proof fn wake_sleeping_why(s: State, w: World, s2: State, w2: World, t: nat)
    requires
        s.n >= 1,
        why(s, w),
        performs(s, w, s2, w2, Step::wake_sleeping(t)),
    ensures
        why(s2, w2),
{
    wake_moves(s, w, s2, t);
}

proof fn wake_awake_why(s: State, w: World, s2: State, w2: World, t: nat)
    requires
        s.n >= 1,
        why(s, w),
        performs(s, w, s2, w2, Step::wake_awake(t)),
    ensures
        why(s2, w2),
{
    wake_moves(s, w, s2, t);
}

/// 欄`t`の起こしの後も`why`は成り立ち、欄0の起こしは`lowering`の待つ起こしである。
proof fn wake_moves(s: State, w: World, s2: State, t: nat)
    requires
        s.n >= 1,
        why(s, w),
        State::next_strong_by(s, s2, Step::wake_sleeping(t)) || State::next_strong_by(
            s,
            s2,
            Step::wake_awake(t),
        ) || State::next_strong_by(s, s2, Step::ended_sleeping(t)) || State::next_strong_by(
            s,
            s2,
            Step::ended_awake(t),
        ),
    ensures
        why(s2, World { lowering: w.lowering && t != 0, ..w }),
{
    wake_frames2(s, s2, t);
    frame2_keeps(s, w, s2);
    if t == 0 {
        unlowered2(s2, w);
    } else {
        assert(World { lowering: w.lowering && t != 0, ..w } == w);
    }
}

/// 起こしは`frames2`を満たし、欄0の起こしはworker 0を眠った形から出す。
proof fn wake_frames2(s: State, s2: State, t: nat)
    requires
        State::next_strong_by(s, s2, Step::wake_sleeping(t)) || State::next_strong_by(
            s,
            s2,
            Step::wake_awake(t),
        ) || State::next_strong_by(s, s2, Step::ended_sleeping(t)) || State::next_strong_by(
            s,
            s2,
            Step::ended_awake(t),
        ),
    ensures
        frames2(s, s2),
        t == 0 ==> !s2.slots[0].sleeping,
{
    reveal(State::next_strong_by);
}

/// worker 0が眠った形にないなら、`lowering`の待つ起こしは済んでいる。
proof fn unlowered2(s: State, w: World)
    requires
        why(s, w),
        !s.slots[0].sleeping,
    ensures
        why(s, World { lowering: false, ..w }),
{
}

/// ループを出るのは止まりの後で、待ちの理由を崩さない。
proof fn leave_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        forall|k: nat| s.hands.dom().contains(k) <==> k < s.n,
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, step),
        step is leave,
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
    assert(w2 == w);
    let k = step->leave_0;
    assert(k < s.n);
    assert(w.stop);
}

proof fn ended_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        s.n >= 1,
        why(s, w),
        performs(s, w, s2, w2, step),
        step is ended_sleeping || step is ended_awake,
    ensures
        why(s2, w2),
{
    if step is ended_sleeping {
        wake_moves(s, w, s2, step->ended_sleeping_0);
    } else {
        wake_moves(s, w, s2, step->ended_awake_0);
    }
}

/// worker 0は止まりの後に眠った形にならない (ST-1)。
proof fn park_why(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, step),
        step is park_begin || step is park_zero,
    ensures
        why(s2, w2),
{
    if step is park_begin {
        park_begin_why(s, w, s2, w2, step->park_begin_0);
    } else {
        park_zero_why(s, w, s2, w2);
    }
}

proof fn park_begin_why(s: State, w: World, s2: State, w2: World, k: nat)
    requires
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, Step::park_begin(k)),
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
    assert(w2 == w);
    assert(s2.hands[0] == s.hands[0]);
    assert(s2.slots[0] == s.slots[0]);
}

proof fn park_zero_why(s: State, w: World, s2: State, w2: World)
    requires
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, Step::park_zero()),
    ensures
        why(s2, w2),
{
    reveal(State::next_strong_by);
    assert(w2 == w);
    assert(!(s2.hands[0] is Verdict));
}

/// 環境の手順は、判定の待ちの理由について不変条件を保つ。登録表を動かすworkerは、`calm`を落とすか、
/// worker 0自身である。
proof fn env_more(s: State, w: World, w2: World)
    requires
        s.calm_means(),
        why(s, w),
        env(s, w, w2),
    ensures
        why(s, w2),
{
    if a_worker_moves_the_registry(s, w, w2) {
        let k = choose|k: nat|
            k < s.n && !(#[trigger] s.slots[k]).sleeping && !(s.hands[k] is Left);
        if k != 0 {
            assert(!s.calm);
        }
        since_falls(s, w, w2);
    } else if a_worker_after_end_moves_the_registry(s, w, w2) || the_outside_moves_the_registry(
        s,
        w,
        w2,
    ) {
        since_falls(s, w, w2);
    } else {
        quiet_more(s, w, w2);
    }
}

/// 登録表の事実が変わるのは、`calm`が落ちたか、worker 0が起きているか、`holds`か止まりがあるときである。
proof fn since_falls(s: State, w: World, w2: World)
    requires
        why(s, w),
        w2 == (World { reg: w2.reg, since: false, ..w }),
        !s.calm || stirs(s, w),
    ensures
        why(s, w2),
{
}

/// mail、`NOTICE`、時計は判定の待ちの理由に現れず、止まりは条件を弱めるだけである。
proof fn quiet_more(s: State, w: World, w2: World)
    requires
        why(s, w),
        mail_moves(w, w2) || stop_rises(w, w2) || the_clock_moves(s, w, w2),
    ensures
        why(s, w2),
{
    if stop_rises(w, w2) {
        stop_more(s, w, w2);
    } else {
        unread_moves(s, w, w2);
    }
}

/// 止まりが立てば、worker 0は`stirs`を満たす。
proof fn stop_more(s: State, w: World, w2: World)
    requires
        why(s, w),
        stop_rises(w, w2),
    ensures
        why(s, w2),
{
    assert(stirs(s, w2));
}

/// 判定の待ちの理由が読まない欄だけが変わる。
proof fn unread_moves(s: State, w: World, w2: World)
    requires
        why(s, w),
        mail_moves(w, w2) || the_clock_moves(s, w, w2),
    ensures
        why(s, w2),
{
    assert(w2.since == w.since && w2.reg == w.reg && w2.lowering == w.lowering && w2.stop
        == w.stop);
    assert(w2.pc_own == w.pc_own && w2.seen_own == w.seen_own);
}

/// 機械の遷移は、判定の待ちの理由について不変条件を保つ。
proof fn more_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        s.invariant(),
        reads(s, w),
        why(s, w),
        performs(s, w, s2, w2, step),
    ensures
        why(s2, w2),
{
    assert(proto::typed(0, s.hands[0], s.virt));
    assert(s.n >= 1);
    assert(forall|k: nat| s.hands.dom().contains(k) <==> k < s.n);
    if step is count {
        count_why(s, w, s2, w2, step);
    } else if step is registry {
        registry_why(s, w, s2, w2, step);
    } else if step is own_running || step is own_owed || step is own_holds || step is own_slot
        || step is own_facts {
        own_why(s, w, s2, w2, step);
    } else if step is lower_holds {
        lower_why(s, w, s2, w2, step);
    } else if step is wake_sleeping || step is wake_awake {
        wake_why(s, w, s2, w2, step);
    } else if step is ended_sleeping || step is ended_awake {
        ended_why(s, w, s2, w2, step);
    } else if step is leave {
        leave_why(s, w, s2, w2, step);
    } else if step is park_begin || step is park_zero {
        park_why(s, w, s2, w2, step);
    } else {
        the_rest_frames2(s, w, s2, w2, step);
        frame2_keeps(s, w, s2);
        unmoved(s, w, s2, w2, step);
    }
}

/// 組の遷移は不変条件を保つ。
pub proof fn next_keeps(s: State, w: World, s2: State, w2: World)
    requires
        s.invariant(),
        agrees(s, w),
        next(s, w, s2, w2),
    ensures
        agrees(s2, w2),
{
    if s2 == s && env(s, w, w2) {
        assert(s.calm_means());
        env_keeps(s, w, w2);
        env_more(s, w, w2);
    } else {
        let step = choose|step: Step| performs(s, w, s2, w2, step);
        assert(proto::typed(0, s.hands[0], s.virt));
        performs_keeps(s, w, s2, w2, step);
        more_keeps(s, w, s2, w2, step);
    }
}

/// ループを出たか出るところのworkerがいれば、止まりは立っている。シェルはENDを立ててからworkerをループから出し、
/// ENDは`clear_end`まで下りず、`Own`は止まりを読むので (ST-1)、その後の判定は`Own`の後に
/// `Stop`と答える。
pub proof fn stop_after_leave(s: State, w: World, k: nat, pc: verdict::Pc, seen: verdict::Seen)
    requires
        agrees(s, w),
        k < s.n,
        s.hands[k] is Leaving || s.hands[k] is Left,
    ensures
        w.stop,
        pc.at is Owned && seen.stop == w.stop ==> verdict::step_spec(pc, seen).1
            == verdict::Effect::Stop,
{
}

// ---- 動けない状態 ----
/// worker `k`が動けない。joinで待ち、待つ仕事の`Joined`が受け箱にないか、worker 0なら判定の`Wait`か`WaitUntil`で
/// 眠った形に、ほかのworkerなら`Sleep`で眠った形にある。受け箱にその`Joined`があれば、待つworkerはそれを取れる。
pub open spec fn blocked(s: State, k: nat) -> bool {
    if k == 0 {
        ||| waiting(s.hands[0]) && s.slots[0].sleeping
        ||| s.slots[0].joining && !s.slots[0].joined.contains(Some(s.slots[0].want))
    } else {
        ||| s.slots[k].sleeping && proto::slept(s.hands[k])
        ||| s.slots[k].joining && !s.slots[k].joined.contains(Some(s.slots[k].want))
    }
}

/// worker 0のほかのworker `k`が、worker 0の門で止められている: 次の効果が`Gate`で、worker 0が時計を進めている。
pub open spec fn gated(s: State, k: nat) -> bool {
    &&& k != 0
    &&& s.hands[k] is Idle
    &&& s.hands[k]->Idle_e == idle::Effect::Gate
    &&& s.slots[0].advancing
}

/// joinで待つworker `k`の待つ仕事の`Joined`が受け箱になければ、その仕事をほかのworker `u`が持つ。
pub proof fn lent_to(s: State, k: nat) -> (u: nat)
    requires
        s.invariant(),
        k < s.n,
        s.slots[k].joining,
        !s.slots[k].joined.contains(Some(s.slots[k].want)),
    ensures
        u < s.n,
        s.held[u] == Some((k, s.slots[k].want)),
{
    assert(s.slots[k].lent.dom().contains(s.slots[k].want));
    s.slots[k].lent[s.slots[k].want]
}

/// 止まりのない間、ループを出ていないworkerがみな動けないなら、joinの仕事を持つworkerはない。持つworkerは眠った
/// 形になく、止まりのない間はループを出ていないので、動けないならjoinで待つ。その仕事を持つworkerは後に取った。
/// 取った時刻は`tick`より前なので、この列は続かない。
pub proof fn no_chain(s: State, w: World, t: nat)
    requires
        s.invariant(),
        agrees(s, w),
        !w.stop,
        forall|k: nat| k < s.n && !(s.hands[k] is Left) ==> #[trigger] blocked(s, k),
        t < s.n,
        s.held[t] is Some,
    ensures
        false,
    decreases s.tick - s.stamp[t],
{
    assert(!s.slots[t].sleeping);
    assert(!(s.hands[t] is Left));
    assert(blocked(s, t));
    let u = lent_to(s, t);
    assert(s.stamp[t] < s.stamp[u]);
    assert(s.stamp[u] < s.tick);
    no_chain(s, w, u);
}

/// 眠った形にあって`Park`の中にいないか、ループを出たworkerは、`running`に数えられない。
pub proof fn nobody_runs(s: Map<nat, SlotG>, h: Map<nat, Pos>, i: nat)
    requires
        forall|k: nat| k < i ==> ((#[trigger] s[k]).sleeping && !proto::mid1(h[k])) || h[k] is Left,
    ensures
        proto::run_sum(s, h, i) == 0,
    decreases i,
{
    if i > 0 {
        nobody_runs(s, h, (i - 1) as nat);
    }
}

/// 門で止められたworkerがいれば、worker 0は時計を持ち、動けない形にも門にもない。
pub proof fn nobody_is_gated(s: State)
    requires
        s.invariant(),
        forall|k: nat| k < s.n && !(s.hands[k] is Left) ==> #[trigger] blocked(s, k) || gated(s, k),
    ensures
        forall|k: nat| k < s.n ==> !(#[trigger] gated(s, k)),
{
    if exists|k: nat| k < s.n && #[trigger] gated(s, k) {
        assert(proto::holding(s.hands[0]));
        assert(proto::roaming(s.hands[0]));
        assert(s.slots[0].lent.len() == 0);
        assert(!(s.hands[0] is Left));
        assert(blocked(s, 0) || gated(s, 0));
        if s.slots[0].joining && !s.slots[0].joined.contains(Some(s.slots[0].want)) {
            vstd::set::lemma_set_contains_len(s.slots[0].lent.dom(), s.slots[0].want);
        }
    }
}

/// worker 0が眠った形にある間は、去るところのworkerも去ったworkerもいない。去るworkerはすべての欄が終わった
/// (`swept`が欄の数に達した) 後にいて、終わったworker 0の欄は眠った形にないからである。
pub proof fn nobody_leaves_while_zero_sleeps(s: State)
    requires
        s.invariant(),
    ensures
        s.slots[0].sleeping ==> forall|k: nat|
            k < s.n ==> !(#[trigger] s.hands[k] is Leaving) && !(s.hands[k] is Left),
{
    if s.slots[0].sleeping {
        assert forall|k: nat| k < s.n implies !(#[trigger] s.hands[k] is Leaving) && !(
        s.hands[k] is Left) by {
            if s.hands[k] is Leaving || s.hands[k] is Left {
                proto::ends_has(s.slots, s.hands, s.swept, s.n, s.n, k);
                proto::ends_has(s.slots, s.hands, s.swept, s.n, s.n, 0);
            }
        }
    }
}

/// `Own`の後に決めた`Wait`か`WaitUntil`は、期限、操作、シグナルを待つタスクか、真と読んだ`holds`を待つ。
pub proof fn waits_on_a_source(pc: verdict::Pc, seen: verdict::Seen)
    ensures
        pc.at is Owned && (verdict::step_spec(pc, seen).1 == verdict::Effect::Wait
            || verdict::step_spec(pc, seen).1 == verdict::Effect::WaitUntil) ==> {
            let r = pc.at->Owned_0;
            r.timer || r.ops || r.signal_waiters || seen.holds
        },
{
}

} // verus!
