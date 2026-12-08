//! スケジューラについて証明する主張 (docs/spec/scheduler.mdの「証明すること」)。`a_closed_root_ends_the_verdict`は
//! 判定の`verdict::step_spec`だけについて述べる。ほかの主張は機械`proto`の`invariant()`を満たす状態について述べ、機械の
//! 到達できる状態はどれもそれを満たす。`wake`と`send`の遷移はいつでも起きうるが、その後の状態も到達できる状態なので、
//! それらの主張を偽にしない。主張の証明に使う補題は`proto.rs`に置く。

#[allow(unused_imports)]
use vstd::prelude::*;

#[allow(unused_imports)]
use crate::proto::{self, proto::State};
#[allow(unused_imports)]
use crate::verdict;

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
/// 3. ループを出たworkerのものも含めて、どの一覧も空である。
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
        forall|k: nat| k < s.n && !(s.hands1[k] is Left) ==> (#[trigger] s.slots1[k]).inbox == 0,
        !s.inbox0,
        forall|k: nat| k < s.n ==> !(#[trigger] s.slots1[k]).joining,
{
}

/// 載った仕事は取り残されない。ループを出たworkerも去るところのworkerもいない間 (worker 0はいつも取る側なので、runに
/// 取る側はいる)、どれかの欄の開いた一覧に仕事があれば、眠った形にない取る側のworkerがいるか、起こしを運ぶworkerが
/// いる (出す呼び出しの中で積んだ後でまだ`waiting`を読んでいないか、受け渡しを決めてまだ行っていないか、`Wake`の
/// 相手を持つ)。取る側の自分の一覧は、`Park`が仕事のある一覧で眠らせないことが守る。メインのworkerは自分の一覧を
/// 見ずに眠るので、その一覧を守るのは出すことの`waiting`の読みである。取る側がどれも眠った形にあるなら、運ばれる起こしは
/// その仕事のためのものである: 一覧はメインのworkerのもので、メインのworker自身が起こしを運び、`Carry`の相手は取る側で
/// ある。ループを出たworkerがいるときは何も述べない。
pub proof fn no_listed_job_is_stranded(s: State, j: nat)
    requires
        s.invariant(),
        forall|k: nat| k < s.n ==> !(#[trigger] s.hands[k] is Left) && !(s.hands[k] is Leaving),
        j < s.n,
        s.slots[j].open > 0,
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

/// worker 0が時計を持つ間 (`hold`から`free`まで)、runは仮想の時計で動き、ループを出ていないほかのworkerはみな休んで
/// いる。休むとは位置のことで、`Park`の最初の手順の後から時計の門を通るまで (`Park`の中、または次の効果が`WakeZero`、
/// `Sleep`か`Gate`) である。位置を持たない遷移 (受け箱を空けること、自分の一覧から取ること、join、`holds`) を休むworkerが
/// 行わないことは、機械でなくST-2に拠る。
pub proof fn the_clock_is_held_at_rest(s: State)
    requires
        s.invariant(),
        proto::holding(s.hands[0]),
    ensures
        s.virt,
        forall|k: nat| 0 < k < s.n ==> proto::resting(#[trigger] s.hands[k]) || s.hands[k] is Left,
{
}

} // verus!
