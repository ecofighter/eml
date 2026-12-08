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
/// `Registry::quiesced`は進行中の操作を0にし、`finish`の`sweep_all`は登録表を片付ける。カーネルが`bye`か`leave`を
/// 断ったworkerも、位置に残ったまま`quiesce_driver`を動かすので、位置は問わない (ST-6)。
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

/// 止まりはいつでも立つ。ENDは`clear_end`まで下りない (ST-1)。そこはモデルの外である。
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
/// - `Own`の呼び出しと`Slot::lower_holds`は、どれもworker 0の欄をシェルの`Mutex`の下で持つ (ST-3)。だから
///   `lower_holds`が`holds`を下ろしてからworker 0を起こすまでの間に、`Own`の遷移は来ない。
/// - `bye`と`leave`: シェルはENDを立ててからworkerをループから出す (ST-1)。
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
        Step::bye_sleeping(_) => w.stop && w2 == w,
        Step::bye_awake(_) => w.stop && w2 == w,
        Step::leave_zero() => w.stop && w2 == w,
        _ => w2 == w,
    }
}

/// 組の最初の状態。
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

/// 世界と機械の組の不変条件。登録表の事実が変わったときは、`calm`が落ちたか、worker 0が眠った形にないか、`holds`が真か、
/// それを下ろした呼び出しがまだworker 0を起こしていないか、止まりが立っている。それを判定はt1か`own_facts`で読む。ループを出たworkerが
/// いれば止まりは立っている。
pub open spec fn agrees(s: State, w: World) -> bool {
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
        agrees(s, w),
        env(s, w, w2),
    ensures
        agrees(s, w2),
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
        agrees(s, w),
        a_worker_moves_the_registry(s, w, w2),
    ensures
        agrees(s, w2),
{
    let k = choose|k: nat| k < s.n && !(#[trigger] s.slots[k]).sleeping && !(s.hands[k] is Left);
    if k != 0 {
        assert(!s.calm);
    }
    registry_moved(s, w, w2);
}

/// mail、`NOTICE`、止まり、時計の手順は、`agrees`の読むものを変えないか、止まりを立てるだけである。
proof fn quiet_keeps(s: State, w: World, w2: World)
    requires
        agrees(s, w),
        mail_moves(w, w2) || stop_rises(w, w2) || the_clock_moves(s, w, w2),
    ensures
        agrees(s, w2),
{
}

/// 登録表の事実が変わっても、判定が`Count`の後にいて、そのことを`calm`、worker 0の眠った形、`holds`、`lowering`か
/// 止まりのどれかが示すなら、不変条件は保たれる。
proof fn registry_moved(s: State, w: World, w2: World)
    requires
        agrees(s, w),
        w2 == (World { reg: w2.reg, since: false, ..w }),
        proto::counted(s.hands[0]) ==> !s.calm || !s.slots[0].sleeping || s.holds || w.lowering
            || w.stop,
    ensures
        agrees(s, w2),
{
}

/// `agrees`がworker 0の位置について読む位置。worker 0の位置がこれでなければ、`agrees`のworker 0についての条件は何も
/// 求めない。
pub open spec fn read(h: Pos) -> bool {
    proto::counted(h) || owning(h) || (h is Verdict && h->Verdict_e == verdict::Effect::Deadlock)
}

/// `agrees`について何も変えない遷移。worker 0の読まれる位置は同じままで、`calm`は上がらず、worker 0は眠った形に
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
        agrees(s, w),
        frames(s, s2, w.stop),
    ensures
        agrees(s2, w),
{
}

/// 判定の`count`から`own_facts`までの遷移、`lower_holds`、`wake`のほかの遷移は、`agrees`について何も変えない。
pub proof fn the_rest_frames(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        performs(s, w, s2, w2, step),
        !(step is count || step is lists_visit || step is lists_end || step is registry
            || step is own_running || step is own_owed || step is own_holds || step is own_slot
            || step is own_facts || step is lower_holds || step is wake_sleeping
            || step is wake_awake),
    ensures
        frames(s, s2, w.stop),
{
    reveal(State::next_strong_by);
    match step {
        Step::send_sleeping(_) => {},
        Step::send_awake(_) => {},
        Step::drain(_) => {},
        Step::join_begin(_) => {},
        Step::join_stop(_) => {},
        Step::join_take(_) => {},
        Step::push(_) => {},
        Step::probe(_) => {},
        Step::take(_) => {},
        Step::inc_sleepers(_) => {},
        Step::dec_sleepers(_) => {},
        Step::inc_searching(_) => {},
        Step::dec_searching(_) => {},
        Step::enlist(_) => {},
        Step::delist(_, _) => {},
        Step::pass_on(_) => {},
        Step::carry_wake_sleeping(_, _) => {},
        Step::carry_wake_awake(_, _) => {},
        Step::scan_take(_, _) => {},
        Step::scan_miss(_, _) => {},
        Step::foreign(_, _) => {},
        Step::scan_end(_) => {},
        Step::park_refuse(_) => {},
        Step::park_begin(_) => {},
        Step::park_dec(_) => {},
        Step::park_undo(_) => {},
        Step::park_zero() => {},
        Step::wake_zero_lower(_) => {},
        Step::sleep_exit(_) => {},
        Step::self_wake(_) => {},
        Step::zero_woke_sleeping() => {},
        Step::zero_woke_awake() => {},
        Step::rise_self(_) => {},
        Step::pass(_) => {},
        Step::rest() => {},
        Step::after_wait(_) => {},
        Step::hold() => {},
        Step::free() => {},
        Step::end_sleeping() => {},
        Step::end_awake() => {},
        Step::raise_holds() => {},
        Step::bye_sleeping(_) => {},
        Step::bye_awake(_) => {},
        Step::leave_peer(_) => {},
        Step::leave_zero() => {},
        _ => {},
    }
}

/// `Count`は`since`を立てる。判定を`Own`の後の決めることで終えるのは`Owned`からの手順だけである。
proof fn count_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        agrees(s, w),
        performs(s, w, s2, w2, step),
        step is count,
    ensures
        agrees(s2, w2),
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
        agrees(s, w),
        performs(s, w, s2, w2, step),
        step is lists_visit || step is lists_end,
    ensures
        agrees(s2, w2),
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
        agrees(s, w),
        performs(s, w, s2, w2, step),
        step is registry,
    ensures
        agrees(s2, w2),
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

/// `Own`の遷移はt1の記録を書き、`holds`と`woken`の読みを運ぶ。
proof fn own_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        proto::typed(0, s.hands[0], s.virt),
        agrees(s, w),
        performs(s, w, s2, w2, step),
        step is own_running || step is own_owed || step is own_holds || step is own_slot
            || step is own_facts,
    ensures
        agrees(s2, w2),
{
    reveal(State::next_strong_by);
}

/// `holds`を下ろすこと。下ろした呼び出しは、`holds`が立っていたなら同じ区間でworker 0を起こす。
proof fn lower_keeps(s: State, w: World, s2: State, w2: World, step: Step)
    requires
        agrees(s, w),
        performs(s, w, s2, w2, step),
        step is lower_holds,
    ensures
        agrees(s2, w2),
{
    reveal(State::next_strong_by);
}

/// worker 0の起こしは、`lowering`の待つ起こしである。
proof fn unlowered(s: State, w: World)
    requires
        agrees(s, w),
        !s.slots[0].sleeping,
        s.slots[0].woken,
    ensures
        agrees(s, World { lowering: false, ..w }),
{
}

/// 欄`t`の起こしは`agrees`について何も変えない。`lowering`を下ろすのは欄0の起こしで、それはworker 0を起こす。
proof fn wake_keeps(s: State, w: World, s2: State, t: nat)
    requires
        agrees(s, w),
        State::next_strong_by(s, s2, Step::wake_sleeping(t)) || State::next_strong_by(
            s,
            s2,
            Step::wake_awake(t),
        ),
    ensures
        agrees(s2, World { lowering: w.lowering && t != 0, ..w }),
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
        agrees(s, w),
        performs(s, w, s2, w2, step),
    ensures
        agrees(s2, w2),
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
    } else {
        the_rest_frames(s, w, s2, w2, step);
        frame_keeps(s, w, s2);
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
    } else {
        let step = choose|step: Step| performs(s, w, s2, w2, step);
        assert(proto::typed(0, s.hands[0], s.virt));
        performs_keeps(s, w, s2, w2, step);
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

} // verus!
