//! スケジューラについて証明する主張 (docs/spec/scheduler.mdの「証明すること」)。`a_closed_root_ends_the_verdict`は
//! 判定の`verdict::step_spec`だけについて述べ、`an_end_is_never_undone`は機械の1つの遷移の前後について述べる。ほかの
//! 主張は機械`proto`の`invariant()`を満たす状態について述べ、機械の到達できる状態はどれもそれを満たす。
//! `a_deadlock_has_no_source`、`the_clock_moves_only_while_held`、`every_block_is_the_end_or_waits_on_a_source`は
//! さらに、機械とrunの外のもの (`world.rs`) の組について述べ、組の到達できる状態はどれも`world::agrees`を満たす。
//! そのうち`the_clock_moves_only_while_held`は、組の1つの手順の前後について述べる。`wake`と`send`の遷移はいつでも
//! 起きうるが、その後の状態も到達できる状態なので、それらの主張を偽にしない。主張の証明に使う補題は`proto.rs`か
//! `world.rs`に置く。

#[allow(unused_imports)]
use vstd::prelude::*;

#[allow(unused_imports)]
use crate::proto::{self, proto::State, proto::Step};
#[allow(unused_imports)]
use crate::verdict;
#[allow(unused_imports)]
use crate::world::{self, World};

verus! {

/// 閉じた根は判定を終える。`Start`から判定の手順 (`verdict::step_spec`) を進め、各効果がそれぞれの読みを返すとする。
/// `Count`がほかのworkerを読まず、`Lists`が載った仕事を読まず、`Registry`が閉じた根を読み、`Own`の読みがみな静かなら
/// (止めるビットがなく、受け箱、`woken`、ほかのworkerの`running`、`owed`、mail、`NOTICE`のどれもない)、判定は
/// `RootClosed`で終わる。期限、操作、シグナルを待つタスク、`holds`が何であっても、`stalled`がどちらでも同じである。
pub proof fn a_closed_root_ends_the_verdict(
    virtual_clock: bool,
    stalled: bool,
    count: verdict::Seen,
    lists: verdict::Seen,
    registry: verdict::Seen,
    own: verdict::Seen,
)
    requires
        !count.others_running,
        !lists.listed,
        registry.root == verdict::RootFact::Closed,
        !own.stop,
        verdict::quiet_spec(own),
    ensures
        ({
            let a = verdict::step_spec(
                verdict::Pc { at: verdict::At::Start, virtual_clock, stalled },
                verdict::unread(),
            );
            let b = verdict::step_spec(a.0, count);
            let c = verdict::step_spec(b.0, lists);
            let d = verdict::step_spec(c.0, registry);
            &&& a.1 == verdict::Effect::Count
            &&& b.1 == verdict::Effect::Lists
            &&& c.1 == verdict::Effect::Registry
            &&& d.1 == verdict::Effect::Own
            &&& verdict::step_spec(d.0, own).1 == verdict::Effect::RootClosed
        }),
{
}

/// 判定がrunを終えるか時計を進めるのは、runが休んでいたときだけである。worker 0の次の効果が`RootClosed`、`Deadlock`か
/// `Advance`なら、その判定の`Own`が`running`を読んだ時点t1で次が成り立つ。これらを答える手順は`Owned`からのものだけで
/// (`verdict::only_owned_decides`)、それを行うのは`own_facts`だけである。`slots1`と`hands1`はt1の欄と位置で、
/// どちらも欄`0..n`を持つ。
///
/// 1. ループを出ていないworkerはみな眠った形にあり、worker 0のほかのworkerは、同じ判定の`Count`が0を読んでから途切れ
///    ずにそうである (`calm1`)。
/// 2. `WakeZero`を負う者はいない (`owing1`もt1のこの事実である)。出す呼び出しの中で起こしを運ぶ者も、受け渡しを決めて
///    まだ行っていない者も、`Carry`を持つ者もいない。
/// 3. ループを出たworkerのものも含めて、どの一覧も空である。ループを出ていないworkerのdeckの語も空である (`deck1`は
///    t1のdeckの語である)。ループを出たworkerのdeckは述べない。
/// 4. ループを出ていないworkerの受け箱は空である。worker 0の受け箱は、`Own`が自分の欄を読んだとき (`own_slot`) にも
///    空だった (`inbox0`)。
/// 5. joinで待つworkerはいない。
///
/// t1の後の`wake`と`send`は除かない。ループを出たworkerがいても、どの行も成り立つ。
pub proof fn the_verdict_ends_only_when_quiet(s: State)
    requires
        s.invariant(),
        proto::decided(s.hands[0]),
    ensures
        forall|k: nat| s.slots1.dom().contains(k) <==> k < s.n,
        forall|k: nat| s.hands1.dom().contains(k) <==> k < s.n,
        s.calm1,
        forall|k: nat| k < s.n ==> (#[trigger] s.slots1[k]).sleeping || s.hands1[k] is Left,
        !s.owing1,
        forall|k: nat|
            k < s.n ==> !proto::owes(#[trigger] s.hands1[k]) && !proto::carrying(s.hands1[k]),
        forall|j: nat| j < s.n ==> (#[trigger] s.slots1[j]).open == 0,
        forall|k: nat|
            k < s.n && !(s.hands1[k] is Left) ==> (#[trigger] s.deck1[k]).top == 0
                && s.deck1[k].bottom == 0,
        forall|k: nat| k < s.n && !(s.hands1[k] is Left) ==> (#[trigger] s.slots1[k]).inbox == 0,
        !s.inbox0,
        forall|k: nat| k < s.n ==> !(#[trigger] s.slots1[k]).joining,
{
}

/// 載った仕事は取り残されない。ループを出たworkerも去るところのworkerもいない間 (worker 0はいつも取る側なので、runに
/// 取る側はいる)、どれかの欄の開いた一覧にセルの仕事があるか、deckにforkが載っていれば、眠った形にない取る側の
/// workerがいるか、起こしを運ぶworkerがいる (出す呼び出しの中で積んだ後でまだ`waiting`を読んでいないか、受け渡しを
/// 決めてまだ行っていないか、`Wake`の相手を持つ)。取る側の自分の一覧は、`Park`が仕事のある一覧で眠らせないことが
/// 守り、deckはどのworkerもforkを持ったまま眠らないことが守る。メインのworkerは自分の一覧を見ずに眠るので、その一覧を
/// 守るのは出すことの`waiting`の読みである。取る側がどれも眠った形にあるなら、運ばれる起こしは
/// その仕事のためのものである: 一覧はメインのworkerのもので、メインのworker自身が起こしを運び、`Carry`の相手は取る側で
/// ある。ループを出たworkerがいるときは何も述べない。
pub proof fn no_listed_job_is_stranded(s: State, j: nat)
    requires
        s.invariant(),
        forall|k: nat| k < s.n ==> !(#[trigger] s.hands[k] is Left) && !(s.hands[k] is Leaving),
        j < s.n,
        s.slots[j].open > 0 || s.deck[j].top < s.deck[j].bottom,
    ensures
        (exists|k: nat| k < s.n && proto::taker(s.mw, k) && !(#[trigger] s.slots[k]).sleeping) || (
        exists|k: nat| k < s.n && proto::carrying(#[trigger] s.hands[k])),
        (forall|k: nat| k < s.n && proto::taker(s.mw, k) ==> (#[trigger] s.slots[k]).sleeping) ==> {
            &&& j != 0 && j == s.mw
            &&& proto::carrying(s.hands[j])
            &&& s.hands[j]->Idle_sub is Carry ==> s.hands[j]->Idle_sub->Carry_t < s.n
                && proto::taker(s.mw, s.hands[j]->Idle_sub->Carry_t)
        },
{
    if proto::rescued(s.mw, s.n, s.hands, s.slots, j) {
        let k = choose|k: nat|
            k < s.n && #[trigger] proto::rescuer(s.mw, s.n, s.hands, s.slots, k, j);
        assert(!s.slots[k].sleeping);
    } else if proto::carrying(s.hands[j]) {
        assert(proto::carrying(s.hands[j]));
    } else {
        assert(!s.slots[j].sleeping);
    }
}

/// 休むworkerはforkを持たない。眠った形にあるか、`Roam`から空きの手順に入った位置にあるか、判定の位置にある
/// workerは、まだ取り戻していないforkも負うforkもなく、そのdeckの語は空である。判定の時点t1のdeckは
/// `the_verdict_ends_only_when_quiet`の3行目が述べる。ループを出たworkerのdeckは述べない。
pub proof fn a_resting_worker_has_no_fork(s: State, k: nat)
    requires
        s.invariant(),
        k < s.n,
        s.slots[k].sleeping || proto::roaming(s.hands[k]) || s.hands[k] is Verdict,
    ensures
        s.fork[k].depth == 0 && !s.fork[k].owing && s.deck[k].top == 0 && s.deck[k].bottom == 0,
{
    assert(proto::deck_agrees(s.deck[k], s.fork[k]));
}

/// forkを持たず何も負わないworkerには、盗まれたforkもない。deckの語は空で、ほかのworkerが持つその仕事はなく
/// (`lent`は空)、受け箱にその`Joined`もない。受け箱を空けること (`drain`) はこの前提を求めるので、受け箱から
/// `Joined`は取り出されない。
pub proof fn a_worker_without_a_fork_has_no_loan(s: State, k: nat)
    requires
        s.invariant(),
        k < s.n,
        s.fork[k].depth == 0 && !s.fork[k].owing,
    ensures
        s.deck[k].top == 0 && s.deck[k].bottom == 0,
        s.slots[k].lent.len() == 0,
        forall|i: int|
            0 <= i < s.slots[k].joined.len() ==> !(#[trigger] s.slots[k].joined[i] is Some),
{
    assert(proto::deck_agrees(s.deck[k], s.fork[k]));
    let q = s.slots[k].joined;
    assert(proto::levels(s.slots[k].spare, s.slots[k].lent, q, s.deck[k].top));
    assert(s.slots[k].lent.dom() =~= Set::empty());
    assert forall|i: int| 0 <= i < q.len() implies !(#[trigger] q[i] is Some) by {
        if q[i] is Some {
            assert(q.contains(q[i]));
            assert(q.contains(Some(q[i]->Some_0)));
        }
    }
}

/// すべての欄が終われば (`swept == n`)、眠った形のworkerもjoinで待つworkerもなく、動けないworker (`world::blocked`)
/// もいない。誰が欄を終えたかにも、そのworkerの位置にもよらない。
pub proof fn the_end_blocks_nobody(s: State)
    requires
        s.invariant(),
        s.swept == s.n,
    ensures
        forall|t: nat|
            t < s.n ==> (#[trigger] s.slots[t]).ended && !s.slots[t].sleeping && !s.slots[t].joining
                && !world::blocked(s, t),
{
    assert forall|t: nat| t < s.n implies (#[trigger] s.slots[t]).ended && !s.slots[t].sleeping
        && !s.slots[t].joining && !world::blocked(s, t) by {
        proto::ends_has(s.slots, s.hands, s.swept, s.n, s.n, t);
    }
}

/// workerが`running`から抜けるのは、すべての欄が終わった後だけである。去るところのworkerと去ったworkerがいれば、
/// すべての欄は終わっている。
pub proof fn a_worker_leaves_after_the_end(s: State, k: nat)
    requires
        s.invariant(),
        k < s.n,
        s.hands[k] is Leaving || s.hands[k] is Left,
    ensures
        s.swept == s.n,
{
    proto::ends_has(s.slots, s.hands, s.swept, s.n, s.n, k);
}

/// worker 0が時計を持つ間 (`hold`から`free`まで)、runは仮想の時計で動き、ループを出ていないほかのworkerはみな休んで
/// いる。休むとは位置のことで、`Park`の最初の手順の後から時計の門を通るまで (`Park`の中、または次の効果が`WakeZero`、
/// `Sleep`か`Gate`) である。位置を持たない遷移 (受け箱を空けること、自分の一覧から取ること、deckを伸ばすこと、join、
/// `holds`) を休むworkerが行わないことは、機械でなくST-2に拠る。
pub proof fn the_clock_is_held_at_rest(s: State)
    requires
        s.invariant(),
        proto::holding(s.hands[0]),
    ensures
        s.virt,
        forall|k: nat| 0 < k < s.n ==> proto::resting(#[trigger] s.hands[k]) || s.hands[k] is Left,
{
}

/// デッドロックには源がない。worker 0の次の効果が`Deadlock`なら、それを決めた`own_facts`の読み`seen_own`と、判定の
/// 手順に渡した位置`pc_own`について次が成り立つ。
///
/// - `Registry`は、期限もシグナルを待つタスクも読まず、根は閉じていなかった。進行中の操作も読まなかったか、driverが
///   何も進められないと答えていた (`stalled`)。
/// - 登録表の事実は、その判定の`Count`から`Own`が`running`を読んだ時点t1まで変わらず (`since1`)、`Registry`が読んだ
///   ものはt1の事実である (`reg1`)。環境が事実を変えるのは、眠った形にないworkerによるときと、ENDの後にループを
///   終えたworkerか呼ぶスレッドが片付けるときだけである (ST-6)。前者は`the_verdict_ends_only_when_quiet`の1行目か
///   `Own`の`woken`の読みが見て、後者は`Own`の止まりの読みが見る。モデルは`holds`が真の間の変化も認め、それは`Own`の
///   `woken`か`holds`の読みが見る。
/// - `Own`は`holds`を偽と読んだ (t1の後の読みである)。mail、`NOTICE`、止まりもworker 0の欄の区間で静かと読んだ
///   (ST-1)。受け箱、`woken`、ほかのworkerの`running`、`owed`も静かだった。
///
/// 機械と世界の組の到達できるどの状態でも成り立つ (`world::agrees`)。
pub proof fn a_deadlock_has_no_source(s: State, w: World)
    requires
        s.invariant(),
        world::agrees(s, w),
        s.hands[0] is Verdict,
        s.hands[0]->Verdict_e == verdict::Effect::Deadlock,
    ensures
        w.pc_own.at is Owned,
        ({
            let r = w.pc_own.at->Owned_0;
            &&& !r.timer
            &&& !r.signal_waiters
            &&& !r.ops || w.pc_own.stalled
            &&& r.root != verdict::RootFact::Closed
        }),
        w.since1,
        w.pc_own.at == verdict::At::Owned(w.reg1),
        !w.seen_own.holds,
        !w.seen_own.mail && !w.seen_own.notice && !w.seen_own.stop,
        verdict::quiet_spec(w.seen_own),
{
    verdict::only_owned_decides(w.pc_own, w.seen_own);
    verdict::step_keeps_the_rules(w.pc_own, w.seen_own);
}

/// 仮想の時計の値は、worker 0が時計を持つ間 (`hold`から`free`まで) だけ変わる。そのとき、ループを出ていないほかの
/// workerはみな休んでいる (`the_clock_is_held_at_rest`)。休むworkerは項を動かさず何も集めない (ST-2) ので、時計が
/// 変わるのは、worker 0のほかのworkerが項を動かさず集めない間だけである。時計を変えるのは環境の手順で、それが
/// worker 0の時計を持つ間だけ起きることはST-4に拠る。機械の遷移は時計を変えない。
pub proof fn the_clock_moves_only_while_held(s: State, w: World, s2: State, w2: World)
    requires
        s.invariant(),
        world::next(s, w, s2, w2),
        s.virt,
        w2.clock != w.clock,
    ensures
        s2 == s,
        proto::holding(s.hands[0]),
        forall|k: nat| 0 < k < s.n ==> proto::resting(#[trigger] s.hands[k]) || s.hands[k] is Left,
{
    if !(s2 == s && world::env(s, w, w2)) {
        let step = choose|step: proto::proto::Step| world::performs(s, w, s2, w2, step);
        assert(w2.clock == w.clock);
    }
    the_clock_is_held_at_rest(s);
}

/// 動けない状態はrunの終わりか、源を待つ。ループを出ていないworkerがみな動けない (joinで待ち、待つ仕事の`Joined`が
/// 受け箱にないか、worker 0なら判定の`Wait`か`WaitUntil`で、ほかのworkerなら`Sleep`で眠った形にある) か、worker 0の
/// 門で止められているなら、次が成り立つ。待つ仕事の`Joined`が受け箱にあれば、待つworkerはそれを取れる。
///
/// - 門で止められたworkerはいない。門が閉じているのはworker 0が時計を持つ間で、そのworker 0は動けない形にない。
/// - worker 0が判定で眠った形にあるなら、ループを出たworkerも去るところのworkerもいない。去るworkerはすべての欄が
///   終わった後にいて、終わったworker 0の欄は眠った形にないからである (`world::nobody_leaves_while_zero_sleeps`)。
/// - 止まりが立っていなければ、joinで待つworkerはなく、worker 0は判定で、ほかのworkerは`Sleep`で眠った形にある。
///   joinで待つworkerの仕事を持つworkerは眠った形になく、ループを出ていないので、動けないならそれもjoinで待つ。その
///   列は、取った時刻が増える向きに続くので終わる。
/// - 止まりが立っていなければ、判定の待つ源が立っている: どこかの区画の期限、進行中の操作、シグナルを待つタスク、
///   `holds`か、`holds`を下ろした呼び出しがまだworker 0を起こしていないこと。さらに、`holds`かその下ろしがなければ、
///   worker 0の待ちは、今の登録表の事実から`verdict::decide_spec`が決める効果である。
/// - 止まりが立っていれば、`Own`の後の判定は、その止まりを読んで`Stop`と答える。
///
/// 機械と世界の組の到達できるどの状態でも成り立つ (`world::agrees`)。
pub proof fn every_block_is_the_end_or_waits_on_a_source(s: State, w: World)
    requires
        s.invariant(),
        world::agrees(s, w),
        forall|k: nat|
            k < s.n && !(s.hands[k] is Left) ==> #[trigger] world::blocked(s, k) || world::gated(
                s,
                k,
            ),
    ensures
        forall|k: nat| k < s.n ==> !(#[trigger] world::gated(s, k)),
        world::waiting(s.hands[0]) && s.slots[0].sleeping ==> forall|k: nat|
            k < s.n ==> !(#[trigger] s.hands[k] is Leaving) && !(s.hands[k] is Left),
        !w.stop ==> world::waiting(s.hands[0]) && s.slots[0].sleeping,
        !w.stop ==> forall|k: nat|
            0 < k < s.n ==> (#[trigger] s.slots[k]).sleeping && proto::slept(s.hands[k]),
        !w.stop ==> forall|k: nat| k < s.n ==> !(#[trigger] s.slots[k]).joining,
        !w.stop ==> w.reg.timer || w.reg.ops || w.reg.signal_waiters || s.holds || w.lowering,
        !w.stop ==> s.holds || w.lowering || s.hands[0]->Verdict_e == verdict::decide_spec(
            w.pc_own.virtual_clock,
            w.pc_own.stalled,
            w.reg,
            w.seen_own.holds,
        ),
        w.stop ==> forall|pc: verdict::Pc, seen: verdict::Seen|
            pc.at is Owned && seen.stop == w.stop ==> (#[trigger] verdict::step_spec(pc, seen)).1
                == verdict::Effect::Stop,
{
    world::nobody_is_gated(s);
    world::nobody_leaves_while_zero_sleeps(s);
    assert forall|k: nat| k < s.n && !(s.hands[k] is Left) implies #[trigger] world::blocked(
        s,
        k,
    ) by {
        assert(world::blocked(s, k) || world::gated(s, k));
    }
    if !w.stop {
        assert(!(s.hands[0] is Left));
        assert(world::blocked(s, 0));
        if !(world::waiting(s.hands[0]) && s.slots[0].sleeping) {
            let u = world::lent_to(s, 0);
            world::no_chain(s, w, u);
        }
        assert forall|k: nat| 0 < k < s.n implies (#[trigger] s.slots[k]).sleeping && proto::slept(
            s.hands[k],
        ) by {
            assert(!(s.hands[k] is Left));
            assert(world::blocked(s, k));
            if !(s.slots[k].sleeping && proto::slept(s.hands[k])) {
                let u = world::lent_to(s, k);
                world::no_chain(s, w, u);
            }
        }
        assert forall|k: nat| k < s.n implies ((#[trigger] s.slots[k]).sleeping && !proto::mid1(
            s.hands[k],
        )) || s.hands[k] is Left by {
            assert(!(s.hands[k] is Left) ==> world::blocked(s, k));
        }
        world::nobody_runs(s.slots, s.hands, s.n);
        assert(!s.owing());
        assert(s.calm);
        verdict::step_keeps_the_rules(w.pc_own, w.seen_own);
        world::waits_on_a_source(w.pc_own, w.seen_own);
    }
}

/// 欄を終えたことは取り消されない。機械のどの遷移の後も、欄の数は変わらず、終わった欄は終わったままで、終えた欄の
/// 数`swept`は減らない。だから、ほかのrunの終わりの主張は、`swept`が欄の数に達した時点から後のどの状態でも成り立つ。
/// 遷移は`world::performs`と同じく`next_strong_by`で読む。弱い`next_by`では、遷移の中の`assert`が偽になる前の状態の
/// 後は何も縛られないからである。到達できる状態では、どの`assert`も機械の不変条件の証明が確かめている。
pub proof fn an_end_is_never_undone(s: State, s2: State, step: Step, t: nat)
    requires
        State::next_strong_by(s, s2, step),
    ensures
        s.slots.dom().contains(t) && s.slots[t].ended ==> s2.slots.dom().contains(t)
            && s2.slots[t].ended,
        s2.n == s.n,
        s.swept <= s2.swept,
{
    reveal(State::next_strong_by);
    match step {
        Step::wake_sleeping(_) => {},
        Step::wake_awake(_) => {},
        Step::send_sleeping(_) => {},
        Step::send_awake(_) => {},
        Step::send_joined(_, _, _) => {},
        Step::drain(_) => {},
        Step::join_begin(_) => {},
        Step::join_stop(_) => {},
        Step::join_take(_, _) => {},
        Step::push(_) => {},
        Step::offer(_) => {},
        Step::pop(_) => {},
        Step::grow(_, _) => {},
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
        Step::scan_take_join(_, _) => {},
        Step::scan_miss(_, _) => {},
        Step::foreign(_, _) => {},
        Step::foreign_join(_, _) => {},
        Step::roam(_) => {},
        Step::unroam(_) => {},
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
        Step::count() => {},
        Step::lists_visit(_) => {},
        Step::lists_end() => {},
        Step::registry(_) => {},
        Step::rest() => {},
        Step::after_wait(_) => {},
        Step::own_running() => {},
        Step::own_owed() => {},
        Step::own_holds() => {},
        Step::own_slot() => {},
        Step::own_facts(_, _, _) => {},
        Step::hold() => {},
        Step::free() => {},
        Step::end_sleeping() => {},
        Step::end_awake() => {},
        Step::raise_holds() => {},
        Step::lower_holds() => {},
        Step::ended_sleeping(_) => {},
        Step::ended_awake(_) => {},
        Step::sweep(_) => {},
        Step::swept_seen(_) => {},
        Step::leave(_) => {},
        _ => {},
    }
}

/// 終わった欄は眠った形になく、joinでも待たない。誰が終えたかにも、その欄のworkerの位置にもよらない。
pub proof fn an_ended_slot_stays_awake(s: State, t: nat)
    requires
        s.invariant(),
        t < s.n,
        s.slots[t].ended,
    ensures
        !s.slots[t].sleeping,
        !s.slots[t].joining,
{
}

/// すべての欄が終わった後に動けない状態は、runの終わりである。ループを出ていないworkerがみな動けないか時計の門で
/// 止められているなら、そのworkerはいない。門で止められたworkerがいないのは`world::nobody_is_gated`による。
pub proof fn a_block_after_the_end_is_the_end(s: State)
    requires
        s.invariant(),
        s.swept == s.n,
        forall|k: nat|
            k < s.n && !(s.hands[k] is Left) ==> #[trigger] world::blocked(s, k) || world::gated(
                s,
                k,
            ),
    ensures
        forall|k: nat| k < s.n ==> #[trigger] s.hands[k] is Left,
{
    world::nobody_is_gated(s);
    the_end_blocks_nobody(s);
    assert forall|k: nat| k < s.n implies #[trigger] s.hands[k] is Left by {
        if !(s.hands[k] is Left) {
            assert(world::blocked(s, k) || world::gated(s, k));
            assert(!world::gated(s, k));
            assert(!s.slots[k].sleeping && !s.slots[k].joining);
        }
    }
}

} // verus!
