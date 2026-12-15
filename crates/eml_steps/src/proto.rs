//! カーネルが行う手順の状態機械`proto`とその不変条件 (docs/implementation/architecture.mdの「`eml_steps`の内部」)。
//! カーネルの状態のトークンはこの機械のもので、カーネルの関数は、状態を変えるたびとworkerの位置を動かすたびに機械の
//! 遷移を行い、状態を読むときはそのトークンを持つ。

use verus_state_machines_macros::tokenized_state_machine;
use vstd::cell::CellId;
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::idle;
use crate::verdict;

verus! {

/// 欄のうち機械が見るもの。`inbox`は受け箱の長さ、`open`は開いた一覧のセルの仕事の数で、`advancing`はworker 0の欄
/// だけで使う。`left`はworkerがループを出たことで、欄の区間の中で読める位置の写しである。`ended`は欄が終わったことで、
/// 一度立つと下りない。`lent`はこの欄のworkerのforkのうちほかのworkerが取って持つものの、段からそれを持つworkerへの
/// 写像、`joined`は受け箱の知らせごとに、それが`Joined`ならその仕事の段である。`want`はjoinで待つworkerが待つ
/// 仕事の段で、`joining`の間だけ意味を持つ。`cells`は段ごとのセルで、`spare`は盗まれてまだ片付いていない段である。
pub ghost struct SlotG {
    pub sleeping: bool,
    pub woken: bool,
    pub joining: bool,
    pub advancing: bool,
    pub left: bool,
    pub ended: bool,
    pub inbox: nat,
    pub open: nat,
    pub lent: Map<nat, nat>,
    pub joined: Seq<Option<nat>>,
    pub want: nat,
    pub cells: Seq<CellId>,
    pub spare: Set<nat>,
}

/// 新しい欄。
pub open spec fn fresh_slot() -> SlotG {
    SlotG {
        sleeping: false,
        woken: false,
        joining: false,
        advancing: false,
        left: false,
        ended: false,
        inbox: 0,
        open: 0,
        lent: Map::empty(),
        joined: Seq::empty(),
        want: 0,
        cells: Seq::empty(),
        spare: Set::empty(),
    }
}

/// workerのdeckの語が言うこと。段`top..bottom`が載ったforkで、`0..top`は盗まれてまだ片付いていない。`ids`は載った
/// 段のセルである。
pub ghost struct DeckG {
    pub top: nat,
    pub bottom: nat,
    pub ids: Map<nat, CellId>,
}

/// workerのkitが知ること。`depth`はまだ取り戻していないforkの数で、`owing`は最も新しいforkが盗まれていて、その
/// `Joined`をまだ取っていないことである。`cells`は段ごとのセルである。
pub ghost struct ForkG {
    pub depth: nat,
    pub owing: bool,
    pub cells: Seq<CellId>,
}

pub open spec fn fresh_deck() -> DeckG {
    DeckG { top: 0, bottom: 0, ids: Map::empty() }
}

pub open spec fn fresh_fork() -> ForkG {
    ForkG { depth: 0, owing: false, cells: Seq::empty() }
}

/// deckの語とkitが合う。持ち主が負っている間は、語は`top == bottom + 1`である。
pub open spec fn deck_agrees(d: DeckG, f: ForkG) -> bool {
    &&& d.bottom == f.depth
    &&& f.depth <= f.cells.len()
    &&& !f.owing ==> d.top <= d.bottom
    &&& f.owing ==> d.top == d.bottom + 1 && f.depth < f.cells.len()
}

/// kitのセルと欄のセルは同じで、載った段のセルはその段のセルである。
pub open spec fn deck_cells(d: DeckG, f: ForkG, c: Seq<CellId>) -> bool {
    &&& f.cells == c
    &&& forall|i: nat| d.top <= i < d.bottom ==> #[trigger] d.ids[i] == f.cells[i as int]
}

/// 並び`q`に、同じ`Some`の値は2度現れない。
pub open spec fn once(q: Seq<Option<nat>>) -> bool {
    forall|a: int, b: int|
        0 <= a < q.len() && 0 <= b < q.len() && a != b && (#[trigger] q[a]) is Some ==> q[a]
            != #[trigger] q[b]
}

/// 盗まれた段: `spare`はちょうど`top`より下の段である。`top`より下の段はどれも、`lent`の鍵か`joined`の`Joined`の
/// 段のどちらか一方で、ほかの段はどちらでもない。`joined`に同じ段の`Joined`は2つない。
pub open spec fn levels(
    spare: Set<nat>,
    lent: Map<nat, nat>,
    joined: Seq<Option<nat>>,
    top: nat,
) -> bool {
    &&& forall|i: nat| #[trigger] spare.contains(i) <==> i < top
    &&& forall|i: nat| #[trigger] lent.dom().contains(i) ==> i < top && !joined.contains(Some(i))
    &&& forall|i: nat| #[trigger] joined.contains(Some(i)) ==> i < top
    &&& forall|i: nat|
        #![trigger lent.dom().contains(i)]
        #![trigger joined.contains(Some(i))]
        i < top ==> lent.dom().contains(i) || joined.contains(Some(i))
    &&& once(joined)
}

/// runの語`waiting`の2つの数。
pub ghost struct Waiting {
    pub sleepers: nat,
    pub searching: nat,
}

/// 空きの手順の効果が覚えるもの。`Pushed`、`Mid1`、`Mid2`は1回の呼び出しの中だけにある: `Pushed`は出す呼び出しが
/// 仕事を積んで`listed`を書き、まだ`waiting`を読んでいない。`Mid1`は`Park`が眠った形になって`owed`を上げ、まだ
/// `running`を減らしていない。`Mid2`は`running`を減らして0にならず、まだ`owed`を下げていない。
pub ghost enum ISub {
    None,
    Pushed,
    Scan { start: nat, done: nat },
    Carry { t: nat },
    Mid1,
    Mid2,
}

/// 判定の効果が覚えるもの。`Lists`は`Lists`の呼び出しの中だけにあり、欄`0..next`の`listed`を読み終え、そのどれかが
/// 0でなかったか (`any`) を覚える。`OwnA`、`OwnB`、`OwnC`は`Own`の1つ目の呼び出しの中だけにあり、`Owned`はその
/// 呼び出しが読んだものである。`Holding`は`hold`から`free`までである。
pub ghost enum VSub {
    None,
    Lists { next: nat, any: bool },
    OwnA { zero: bool },
    OwnB { zero: bool, owed0: bool },
    OwnC { zero: bool, owed0: bool, holds: bool },
    Owned { inbox: bool, woken: bool, running: bool, owed: bool, holds: bool },
    Holding,
}

/// workerの位置。位置は次に行う手順で、`idle::step_spec`か`verdict::step_spec`が最後に答えた効果`e`と、それが導く
/// 位置`pc`である。効果`Work`の答えは`Work`にする。`Verdict`はworker 0の`Sleep`の中の判定である。
#[allow(inconsistent_fields)]
pub ghost enum Pos {
    Work,
    /// 項と項の間で、何も出しておらず (forkを持たず、負わず、ほかのworkerが持つforkもなく)、何も持たず、ほかの一覧から
    /// 取るか空きの手順に入るところ。
    Roam,
    Idle { pc: idle::Pc, e: idle::Effect, sub: ISub },
    Verdict { pc: verdict::Pc, e: verdict::Effect, sub: VSub },
    /// `Work`で、すべての欄が終わったこと (`swept == n`) を読んだ。続くのは`leave`だけである。
    Leaving,
    Left,
}

/// 何も読んでいない`idle::Seen`。
pub open spec fn unread() -> idle::Seen {
    idle::unread()
}

/// 空きの手順の答え`r`を、覚えるもの`sub`とともに位置にする。
pub open spec fn put(r: (idle::Pc, idle::Effect), sub: ISub) -> Pos {
    if r.1 == idle::Effect::Work {
        Pos::Work
    } else {
        Pos::Idle { pc: r.0, e: r.1, sub }
    }
}

pub open spec fn norm(r: (idle::Pc, idle::Effect)) -> Pos {
    put(r, ISub::None)
}

pub open spec fn judged(r: (verdict::Pc, verdict::Effect)) -> Pos {
    Pos::Verdict { pc: r.0, e: r.1, sub: VSub::None }
}

/// worker `k`の入口`at`の最初の手順。
pub open spec fn entry(k: nat, virt: bool, at: idle::At) -> (idle::Pc, idle::Effect) {
    idle::step_spec(idle::Pc { at, worker_0: k == 0, virtual_clock: virt }, unread())
}

/// 判定の入口`Start`の最初の手順。
pub open spec fn start(virt: bool) -> (verdict::Pc, verdict::Effect) {
    verdict::step_spec(
        verdict::Pc { at: verdict::At::Start, virtual_clock: virt, stalled: false },
        verdict::unread(),
    )
}

/// `Park`の呼び出しの中で、最初の手順の後。
pub open spec fn mid(h: Pos) -> bool {
    h is Idle && (h->Idle_sub is Mid1 || h->Idle_sub is Mid2)
}

pub open spec fn mid1(h: Pos) -> bool {
    h is Idle && h->Idle_sub is Mid1
}

/// 次の効果が`WakeZero`である: `running`を0にして、まだworker 0を起こしていない。
pub open spec fn owes(h: Pos) -> bool {
    h is Idle && h->Idle_e == idle::Effect::WakeZero
}

pub open spec fn slept(h: Pos) -> bool {
    h is Idle && h->Idle_e == idle::Effect::Sleep
}

pub open spec fn risen(h: Pos) -> bool {
    h is Idle && h->Idle_e == idle::Effect::Gate
}

/// `Park`の最初の手順から時計の門を通るまで。
pub open spec fn resting(h: Pos) -> bool {
    mid(h) || owes(h) || slept(h) || risen(h)
}

/// workerが眠った形でいられる位置。worker 0の眠りは判定である。
pub open spec fn parked(k: nat, h: Pos) -> bool {
    if k == 0 {
        (slept(h) && h->Idle_pc.at is Slept) || h is Verdict
    } else {
        mid(h) || owes(h) || slept(h)
    }
}

/// `sleepers`に数えられている。worker 0の判定は空きの手順の`Sleep`の中にある。
pub open spec fn sleeper(h: Pos) -> bool {
    match h {
        Pos::Idle { pc, .. } => idle::sleeper_at(pc.at),
        Pos::Verdict { .. } => true,
        _ => false,
    }
}

/// `searching`に数えられている。
pub open spec fn searcher(h: Pos) -> bool {
    match h {
        Pos::Idle { pc, .. } => idle::searcher_at(pc.at),
        _ => false,
    }
}

/// 眠りの集合から`k`を除く。`k`がいなければ何も変えない。
pub open spec fn unlist(s: Seq<nat>, k: nat) -> Seq<nat> {
    if s.contains(k) {
        s.remove(s.index_of(k))
    } else {
        s
    }
}

/// `delist`が`k`を除いても、`pass_on`が`drop_last`で末尾を取り出しても、ほかの載ったworkerは残る。集合から消える
/// のは遷移が名指すworkerだけなので、ほかのworkerは起こされる当てを失わない。
pub proof fn set_keeps(s: Seq<nat>, k: nat)
    ensures
        forall|t: nat| #[trigger] s.contains(t) && t != k ==> unlist(s, k).contains(t),
        forall|t: nat| #[trigger] s.contains(t) ==> s.push(k).contains(t),
        s.push(k).contains(k),
        s.len() > 0 ==> forall|t: nat| #[trigger]
            s.contains(t) && t != s.last() ==> s.drop_last().contains(t),
{
    assert(s.push(k)[s.len() as int] == k);
    assert forall|t: nat| #[trigger] s.contains(t) implies s.push(k).contains(t) by {
        let j = choose|j: int| 0 <= j < s.len() && s[j] == t;
        assert(s.push(k)[j] == t);
    }
    assert forall|t: nat| #[trigger] s.contains(t) && t != k implies unlist(s, k).contains(t) by {
        let j = choose|j: int| 0 <= j < s.len() && s[j] == t;
        if s.contains(k) {
            let i = s.index_of(k);
            s.remove_ensures(i);
            if j < i {
                assert(s.remove(i)[j] == t);
            } else {
                assert(j != i);
                assert(s.remove(i)[j - 1] == t);
            }
        }
    }
    if s.len() > 0 {
        assert forall|t: nat| #[trigger]
            s.contains(t) && t != s.last() implies s.drop_last().contains(t) by {
            let j = choose|j: int| 0 <= j < s.len() && s[j] == t;
            assert(j < s.len() - 1);
            assert(s.drop_last()[j] == t);
        }
    }
}

/// 取る側 (分かれた席のメインのworkerでないworker)。worker 0はいつも取る側である。
pub open spec fn taker(mw: nat, k: nat) -> bool {
    k == 0 || k != mw
}

/// 走査が欄`start`から巡る順にほかの欄を`done`個訪れた後、次に訪れる欄。`k`は走査するworkerである。
pub open spec fn visit(n: nat, k: nat, start: nat, done: nat) -> int {
    let others = n - 1;
    let first: int = if start < k {
        start as int
    } else {
        start - 1
    };
    let i: int = if first + done < others {
        first + done
    } else {
        first + done - others
    };
    if i < k {
        i
    } else {
        i + 1
    }
}

/// `j`は、worker `k`の走査が欄`start`から`done`個訪れた後に訪れる欄である。
pub open spec fn visits(n: nat, k: nat, start: nat, done: nat, j: nat) -> bool {
    &&& k < n
    &&& start < n
    &&& start != k
    &&& done + 1 < n
    &&& j == visit(n, k, start, done)
}

/// 走査の位置`h`の始めの欄。まだ何も訪れていなければ、今訪れる欄`j`である。
pub open spec fn scan_start(h: Pos, j: nat) -> nat {
    if h->Idle_sub is Scan {
        h->Idle_sub->Scan_start
    } else {
        j
    }
}

/// 走査の位置`h`が訪れた欄の数。
pub open spec fn scan_done(h: Pos) -> nat {
    if h->Idle_sub is Scan {
        h->Idle_sub->Scan_done
    } else {
        0
    }
}

pub open spec fn holding(h: Pos) -> bool {
    h is Verdict && h->Verdict_sub is Holding
}

/// worker 0が`Count`で0を読んだ後、`Own`の1つ目の呼び出しの前。`Lists`の呼び出しの中も含む。
pub open spec fn counted(h: Pos) -> bool {
    &&& h is Verdict
    &&& h->Verdict_sub is None || (h->Verdict_sub is Lists && h->Verdict_e
        == verdict::Effect::Lists)
    &&& h->Verdict_e == verdict::Effect::Lists || (h->Verdict_e == verdict::Effect::Registry
        && h->Verdict_pc.at is Registered) || h->Verdict_e == verdict::Effect::Own
}

/// `Lists`の呼び出しが次に読む欄。まだ何も読んでいなければ0である。
pub open spec fn lists_next(sub: VSub) -> nat {
    if sub is Lists {
        sub->Lists_next
    } else {
        0
    }
}

/// `Lists`の呼び出しが、読んだ欄のどれかの`listed`を0でないと読んだ。
pub open spec fn lists_any(sub: VSub) -> bool {
    sub is Lists && sub->Lists_any
}

/// worker 0が`Count`で0を読んだ後、`Own`がまだ自分の欄を読んでいない。
pub open spec fn zeroed(h: Pos) -> bool {
    ||| counted(h)
    ||| h is Verdict && h->Verdict_sub == (VSub::OwnA { zero: true })
    ||| h is Verdict && h->Verdict_sub is OwnB && h->Verdict_sub->OwnB_zero
    ||| h is Verdict && h->Verdict_sub is OwnC && h->Verdict_sub->OwnC_zero
}

/// `Own`が`running`と`owed`をどちらも0と読み、まだ欄を読んでいない。
pub open spec fn both_zero(h: Pos) -> bool {
    ||| h is Verdict && h->Verdict_sub == (VSub::OwnB { zero: true, owed0: true })
    ||| h is Verdict && h->Verdict_sub is OwnC && h->Verdict_sub->OwnC_zero
        && h->Verdict_sub->OwnC_owed0
}

/// `Own`が読んだものが静かである。
pub open spec fn quiet(h: Pos) -> bool {
    &&& h is Verdict
    &&& h->Verdict_sub is Owned
    &&& !h->Verdict_sub->Owned_inbox
    &&& !h->Verdict_sub->Owned_woken
    &&& !h->Verdict_sub->Owned_running
    &&& !h->Verdict_sub->Owned_owed
}

/// `Own`が`running`を0と読んだ: `Own`の1つ目の呼び出しの中か、それが読んだもの。
pub open spec fn read_zero(h: Pos) -> bool {
    ||| h is Verdict && h->Verdict_sub == (VSub::OwnA { zero: true })
    ||| h is Verdict && h->Verdict_sub is OwnB && h->Verdict_sub->OwnB_zero
    ||| h is Verdict && h->Verdict_sub is OwnC && h->Verdict_sub->OwnC_zero
    ||| h is Verdict && h->Verdict_sub is Owned && !h->Verdict_sub->Owned_running
}

/// 判定が`Own`の後にrunを終えるか時計を進めると決めた: 次の効果が`RootClosed`、`Deadlock`か`Advance`である。
/// これらを答えるのは`Owned`からの手順だけで (`verdict::only_owned_decides`)、それを行うのは`own_facts`だけである。
pub open spec fn decided(h: Pos) -> bool {
    &&& h is Verdict
    &&& h->Verdict_e == verdict::Effect::RootClosed || h->Verdict_e == verdict::Effect::Deadlock
        || h->Verdict_e == verdict::Effect::Advance
}

/// 起こしを運んでいる: 出す呼び出しの中で仕事を積んでまだ`waiting`を読んでいないか、受け渡しを決めてまだ行って
/// いないか、起こす相手 (`Carry`) を持つ。
pub open spec fn carrying(h: Pos) -> bool {
    &&& h is Idle
    &&& h->Idle_sub is Pushed || h->Idle_e == idle::Effect::PassOn || (h->Idle_e
        == idle::Effect::Wake && h->Idle_sub is Carry)
}

/// 眠りの集合に載る位置: `Enlist`を行ってから`Delist`を行うまで。worker 0の判定は`Sleep`の中にある。
pub open spec fn enrolled(h: Pos) -> bool {
    match h {
        Pos::Idle { pc, .. } => match pc.at {
            idle::At::LoweredSearching
            | idle::At::Scanned
            | idle::At::Parked
            | idle::At::WokeZero
            | idle::At::Slept
            | idle::At::Risen
            | idle::At::Delisted { .. } => true,
            _ => false,
        },
        Pos::Verdict { .. } => true,
        _ => false,
    }
}

/// `h`は`t`を起こす相手として持ち (`Carry`)、次の効果`Wake`でそれを起こす。効果も含めるのは、ほかの効果を求める遷移
/// では、動く位置が誰も運んでいないことがすぐ分かるようにするためである。
pub open spec fn carries(h: Pos, t: nat) -> bool {
    h is Idle && h->Idle_e == idle::Effect::Wake && h->Idle_sub == (ISub::Carry { t })
}

/// どれかの位置が`t`を起こす相手として持つ。集合から取り出されたworkerは、この位置がまだ起こしを負うので見失われない。
pub open spec fn carried(h: Map<nat, Pos>, n: nat, t: nat) -> bool {
    exists|p: nat| p < n && #[trigger] carries(h[p], t)
}

/// 眠りの走査の中 (`Enlist`か`DecSearching`の後の`Scan`)。訪れた欄の数は見ない。集合に載っていることは、どの欄を
/// もう見たかによらないからである。
pub open spec fn sleep_scan(h: Pos) -> bool {
    h is Idle && h->Idle_e == idle::Effect::Scan && h->Idle_pc.at is Scanned
}

/// 起こされなければ仕事を取らずに眠る形: 眠りの走査の中か、`Park`を行うところかその中か、`WakeZero`を負うか、眠った
/// 形にある。`woken`は`popped`の結論の側に置く。受け箱を見ないのは、受け箱を空けること (`drain`) が位置を使わず、
/// 受け箱を当てにすると不変条件が保てないからである。
pub open spec fn doomed(h: Pos, s: SlotG) -> bool {
    ||| sleep_scan(h)
    ||| h is Idle && h->Idle_e == idle::Effect::Park
    ||| owes(h)
    ||| s.sleeping
}

/// 探索で何も取らずに集合に載り直したworkerが、`searching`を下げて眠りの走査に入る前。このworkerはもう`Enlist`を
/// 行ったので、`popped`はここから眠りの走査へ事実を運ぶ。
pub open spec fn rescanning(h: Pos) -> bool {
    h is Idle && h->Idle_e == idle::Effect::DecSearching && h->Idle_pc.at is LoweredSearching
}

/// worker `k`の走査が欄`start`から巡る順に訪れるとき、欄`j`を何番目 (0から) に訪れるか。`visit`の逆で、走査がもう
/// 欄`j`を見たかを、訪れた欄を数え上げずに`order < done`で言うためにある。
pub open spec fn order(n: nat, k: nat, start: nat, j: nat) -> int {
    let first: int = if start < k {
        start as int
    } else {
        start - 1
    };
    let i: int = if j < k {
        j as int
    } else {
        j - 1
    };
    if i >= first {
        i - first
    } else {
        i + (n - 1) - first
    }
}

/// 走査はほかの欄をそれぞれ1度ずつ訪れる。`done`番目の訪問は`order`が`done`の欄を訪れ、`n - 1`個訪れた走査は
/// ほかの欄をみな見た。
pub proof fn orders(n: nat, k: nat, start: nat)
    requires
        k < n,
        start < n,
        start != k,
    ensures
        forall|j: nat| j < n && j != k ==> 0 <= #[trigger] order(n, k, start, j) < n - 1,
        forall|a: nat, b: nat|
            a < n && b < n && a != k && b != k && #[trigger] order(n, k, start, a)
                == #[trigger] order(n, k, start, b) ==> a == b,
        forall|d: nat|
            d + 1 < n ==> 0 <= #[trigger] visit(n, k, start, d) < n && visit(n, k, start, d) != k
                && order(n, k, start, visit(n, k, start, d) as nat) == d,
{
}

/// 取る側の`k`は、起こされなければ欄`j`の仕事を取らずに眠る: 眠りの走査で欄`j`をもう空と見たか、`Park`を行う
/// ところかその中か、`WakeZero`を負うか、眠った形にある。`doomed`と違って走査がどの欄を見たかを見る。受け箱を見ない
/// 理由は`doomed`と同じである。
pub open spec fn doomed_for(n: nat, k: nat, j: nat, h: Pos, s: SlotG) -> bool {
    &&& !s.woken
    &&& {
        ||| sleep_scan(h) && h->Idle_sub is Scan && order(n, k, h->Idle_sub->Scan_start, j)
            < h->Idle_sub->Scan_done
        ||| h is Idle && h->Idle_e == idle::Effect::Park
        ||| owes(h)
        ||| s.sleeping
    }
}

/// `k`は欄`j`の仕事をまだ取りうる取る側のworkerである。
pub open spec fn rescuer(
    mw: nat,
    n: nat,
    h: Map<nat, Pos>,
    s: Map<nat, SlotG>,
    k: nat,
    j: nat,
) -> bool {
    &&& taker(mw, k)
    &&& k != j
    &&& !doomed_for(n, k, j, h[k], s[k])
}

/// 欄`j`の仕事をまだ取りうる取る側のworkerがいる。
pub open spec fn rescued(mw: nat, n: nat, h: Map<nat, Pos>, s: Map<nat, SlotG>, j: nat) -> bool {
    exists|k: nat| k < n && #[trigger] rescuer(mw, n, h, s, k, j)
}

/// 欄`a`から`b`への変化は、workerをより眠りに近づけない: `woken`を下ろさず、眠った形を始めない。
pub open spec fn calmer(a: SlotG, b: SlotG) -> bool {
    &&& a.woken ==> b.woken
    &&& b.sleeping ==> a.sleeping
}

/// `k`のほかの位置は同じで、`k`のほかの欄はより眠りに近づかず、`k`自身は`x`のほかの欄の仕事を取りうるままなら、
/// `x`のほかの欄の仕事を取りうるworkerはまだいる。遷移が動かすのは1つの位置だけなので、`guard`はこれで保たれる。
pub proof fn rescued_kept(
    mw: nat,
    n: nat,
    h1: Map<nat, Pos>,
    s1: Map<nat, SlotG>,
    h2: Map<nat, Pos>,
    s2: Map<nat, SlotG>,
    k: nat,
    x: nat,
)
    requires
        forall|i: nat| i < n && i != k ==> h1[i] == h2[i],
        forall|i: nat| #![trigger s1[i]] #![trigger s2[i]] i < n && i != k ==> calmer(s1[i], s2[i]),
        forall|j: nat|
            j < n && j != x && #[trigger] rescuer(mw, n, h1, s1, k, j) ==> rescuer(
                mw,
                n,
                h2,
                s2,
                k,
                j,
            ),
    ensures
        forall|j: nat|
            #![trigger rescued(mw, n, h1, s1, j)]
            #![trigger rescued(mw, n, h2, s2, j)]
            j < n && j != x && rescued(mw, n, h1, s1, j) ==> rescued(mw, n, h2, s2, j),
{
    assert forall|j: nat| j < n && j != x && rescued(mw, n, h1, s1, j) implies rescued(
        mw,
        n,
        h2,
        s2,
        j,
    ) by {
        let i = choose|i: nat| i < n && #[trigger] rescuer(mw, n, h1, s1, i, j);
        assert(rescuer(mw, n, h2, s2, i, j));
    }
}

/// `searching`が0でなければ、探すworkerがいる。
pub proof fn some_searcher(h: Map<nat, Pos>, i: nat) -> (k: nat)
    requires
        search_sum(h, i) > 0,
    ensures
        k < i,
        searcher(h[k]),
    decreases i,
{
    if search1(h[(i - 1) as nat]) > 0 {
        (i - 1) as nat
    } else {
        some_searcher(h, (i - 1) as nat)
    }
}

/// 空きの手順の入口`Idle`か`Search`から入り、`PassOn`か`Work`に進むまでの位置。出すことの位置とメインのworkerの位置
/// は含まない。
pub open spec fn wander_at(at: idle::At) -> bool {
    match at {
        idle::At::RaisedSleepers { .. }
        | idle::At::Enlisted { .. }
        | idle::At::LoweredSearching
        | idle::At::Scanned
        | idle::At::Parked
        | idle::At::WokeZero
        | idle::At::Slept
        | idle::At::Risen
        | idle::At::Delisted { .. }
        | idle::At::LoweredSleepers { .. }
        | idle::At::RaisedSearching
        | idle::At::Searched
        | idle::At::Found => true,
        _ => false,
    }
}

/// `Roam`から空きの手順に入った位置。worker 0の判定は空きの手順の`Sleep`の中にある。
pub open spec fn roaming(h: Pos) -> bool {
    ||| h is Roam
    ||| h is Idle && wander_at(h->Idle_pc.at)
    ||| h is Verdict
}

/// 空きの手順で入口`Idle`と`Search`のほかから`wander_at`の位置へは進まない。
pub proof fn wander_step(pc: idle::Pc, s: idle::Seen)
    ensures
        wander_at(idle::step_spec(pc, s).0.at) ==> wander_at(pc.at) || pc.at is Idle
            || pc.at is Search,
{
}

/// メインのworkerだけの位置 (入口`MainPark`から`Work`に戻るまで)。
pub open spec fn main_at(at: idle::At) -> bool {
    ||| at is MainPark
    ||| at is MainParked
    ||| at is MainWokeZero
    ||| at is MainSlept
    ||| at is MainRisen
}

/// 欄`s`と位置`h`の組で、runが休んでいる: ループを出ていないworkerはみな眠った形にあり、`WakeZero`を負う者も起こしを
/// 運ぶ者もなく、どの一覧も空で、ループを出ていないworkerの受け箱は空で、joinで待つworkerはいない。
pub open spec fn rested(n: nat, s: Map<nat, SlotG>, h: Map<nat, Pos>) -> bool {
    &&& forall|k: nat| k < n ==> (#[trigger] s[k]).sleeping || h[k] is Left
    &&& forall|k: nat| k < n ==> !owes(#[trigger] h[k]) && !carrying(h[k])
    &&& forall|k: nat| k < n ==> (#[trigger] s[k]).open == 0
    &&& forall|k: nat| k < n && !(h[k] is Left) ==> (#[trigger] s[k]).inbox == 0
    &&& forall|k: nat| k < n ==> !(#[trigger] s[k]).joining
}

pub open spec fn terminal(e: verdict::Effect) -> bool {
    e == verdict::Effect::Restart || e == verdict::Effect::RootClosed || e == verdict::Effect::Stop
        || e == verdict::Effect::Deadlock
}

/// 空きの手順の効果`e`が導く位置。`step_spec`の答えはどれもこれを満たす。
pub open spec fn ipair(at: idle::At, e: idle::Effect) -> bool {
    match e {
        idle::Effect::Push => at is Pushed,
        idle::Effect::PassOn => at is PassedOn,
        idle::Effect::Wake => at is Woke,
        idle::Effect::IncSleepers => at is RaisedSleepers,
        idle::Effect::DecSleepers => at is LoweredSleepers,
        idle::Effect::IncSearching => at is RaisedSearching,
        idle::Effect::DecSearching => at is LoweredSearching || at is Found,
        idle::Effect::Enlist => at is Enlisted,
        idle::Effect::Delist => at is Delisted,
        idle::Effect::Scan => at is Scanned || at is Searched,
        idle::Effect::Park => at is Parked || at is MainParked,
        idle::Effect::WakeZero => at is WokeZero || at is MainWokeZero,
        idle::Effect::Sleep => at is Slept || at is MainSlept,
        idle::Effect::Gate => at is Risen || at is MainRisen,
        idle::Effect::Work => at is Done,
    }
}

/// 判定の効果`e`が導く位置。
pub open spec fn vpair(at: verdict::At, e: verdict::Effect) -> bool {
    match at {
        verdict::At::Start => false,
        verdict::At::Counted => e == verdict::Effect::Count,
        verdict::At::Listed => e == verdict::Effect::Lists,
        verdict::At::Busy => e == verdict::Effect::Registry,
        verdict::At::Registered => e == verdict::Effect::Registry,
        verdict::At::Owned(_) => e == verdict::Effect::Own,
        verdict::At::Waited => e == verdict::Effect::Wait,
        verdict::At::WaitedUntil => e == verdict::Effect::WaitUntil,
        verdict::At::Advanced => e == verdict::Effect::Advance,
        verdict::At::End => terminal(e),
    }
}

/// 位置が持ち主`k`の種類のものである。
pub open spec fn typed(k: nat, h: Pos, virt: bool) -> bool {
    match h {
        Pos::Idle { pc, e, sub } => {
            &&& pc.worker_0 == (k == 0)
            &&& pc.virtual_clock == virt
            &&& e != idle::Effect::Work
            &&& ipair(pc.at, e)
            &&& (sub is Mid1 || sub is Mid2) ==> e == idle::Effect::Park && k != 0
            &&& sub is Pushed ==> e == idle::Effect::Push
            &&& main_at(pc.at) ==> k != 0
        },
        Pos::Verdict { pc, e, sub } => {
            &&& k == 0
            &&& pc.virtual_clock == virt
            &&& vpair(pc.at, e)
            &&& (sub is OwnA || sub is OwnB || sub is OwnC || sub is Owned) ==> e
                == verdict::Effect::Own
            &&& sub is Lists ==> e == verdict::Effect::Lists
            &&& sub is Holding ==> e == verdict::Effect::Advance
        },
        _ => true,
    }
}

pub proof fn ipair_step(pc: idle::Pc, s: idle::Seen)
    ensures
        ipair(idle::step_spec(pc, s).0.at, idle::step_spec(pc, s).1),
        main_at(idle::step_spec(pc, s).0.at) ==> main_at(pc.at),
        idle::step_spec(pc, s).0.worker_0 == pc.worker_0,
        idle::step_spec(pc, s).0.virtual_clock == pc.virtual_clock,
        forall|sub: ISub|
            #![trigger put(idle::step_spec(pc, s), sub)]
            put(idle::step_spec(pc, s), sub) is Work || put(idle::step_spec(pc, s), sub) is Idle,
{
}

pub proof fn vpair_step(pc: verdict::Pc, s: verdict::Seen)
    ensures
        vpair(verdict::step_spec(pc, s).0.at, verdict::step_spec(pc, s).1),
        verdict::step_spec(pc, s).0.virtual_clock == pc.virtual_clock,
        judged(verdict::step_spec(pc, s)) is Verdict,
{
}

pub open spec fn run1(s: SlotG, h: Pos) -> nat {
    match h {
        Pos::Left => 0nat,
        _ => (if s.sleeping {
            0nat
        } else {
            1nat
        }) + (if mid1(h) {
            1nat
        } else {
            0nat
        }),
    }
}

pub open spec fn owe1(h: Pos) -> nat {
    if mid(h) || owes(h) {
        1nat
    } else {
        0nat
    }
}

pub open spec fn sleep1(h: Pos) -> nat {
    if sleeper(h) {
        1nat
    } else {
        0nat
    }
}

pub open spec fn search1(h: Pos) -> nat {
    if searcher(h) {
        1nat
    } else {
        0nat
    }
}

pub open spec fn run_sum(s: Map<nat, SlotG>, h: Map<nat, Pos>, i: nat) -> nat
    decreases i,
{
    if i == 0 {
        0
    } else {
        run_sum(s, h, (i - 1) as nat) + run1(s[(i - 1) as nat], h[(i - 1) as nat])
    }
}

pub open spec fn owe_sum(h: Map<nat, Pos>, i: nat) -> nat
    decreases i,
{
    if i == 0 {
        0
    } else {
        owe_sum(h, (i - 1) as nat) + owe1(h[(i - 1) as nat])
    }
}

pub open spec fn sleep_sum(h: Map<nat, Pos>, i: nat) -> nat
    decreases i,
{
    if i == 0 {
        0
    } else {
        sleep_sum(h, (i - 1) as nat) + sleep1(h[(i - 1) as nat])
    }
}

pub open spec fn search_sum(h: Map<nat, Pos>, i: nat) -> nat
    decreases i,
{
    if i == 0 {
        0
    } else {
        search_sum(h, (i - 1) as nat) + search1(h[(i - 1) as nat])
    }
}

/// 下の`i`個で`k`のほかは同じ2つの状態の和は、`k`の項だけ違う。
pub proof fn run_sum_at(
    s1: Map<nat, SlotG>,
    h1: Map<nat, Pos>,
    s2: Map<nat, SlotG>,
    h2: Map<nat, Pos>,
    k: nat,
    i: nat,
)
    requires
        forall|j: nat| j < i && j != k ==> s1[j] == s2[j] && h1[j] == h2[j],
    ensures
        k < i ==> run_sum(s2, h2, i) + run1(s1[k], h1[k]) == run_sum(s1, h1, i) + run1(
            s2[k],
            h2[k],
        ),
        k >= i ==> run_sum(s2, h2, i) == run_sum(s1, h1, i),
    decreases i,
{
    if i > 0 {
        run_sum_at(s1, h1, s2, h2, k, (i - 1) as nat);
    }
}

pub proof fn run_sum_le(s: Map<nat, SlotG>, h: Map<nat, Pos>, i: nat)
    ensures
        run_sum(s, h, i) <= 2 * i,
    decreases i,
{
    if i > 0 {
        run_sum_le(s, h, (i - 1) as nat);
    }
}

pub proof fn run_sum_ge(s: Map<nat, SlotG>, h: Map<nat, Pos>, k: nat, i: nat)
    requires
        k < i,
    ensures
        run_sum(s, h, i) >= run1(s[k], h[k]),
        run_sum(s, h, i) + 2 <= 2 * i + run1(s[k], h[k]),
    decreases i,
{
    if i - 1 > k {
        run_sum_ge(s, h, k, (i - 1) as nat);
    } else {
        run_sum_le(s, h, (i - 1) as nat);
    }
}

pub proof fn owe_sum_at(h1: Map<nat, Pos>, h2: Map<nat, Pos>, k: nat, i: nat)
    requires
        forall|j: nat| j < i && j != k ==> h1[j] == h2[j],
    ensures
        k < i ==> owe_sum(h2, i) + owe1(h1[k]) == owe_sum(h1, i) + owe1(h2[k]),
        k >= i ==> owe_sum(h2, i) == owe_sum(h1, i),
    decreases i,
{
    if i > 0 {
        owe_sum_at(h1, h2, k, (i - 1) as nat);
    }
}

pub proof fn owe_sum_le(h: Map<nat, Pos>, i: nat)
    ensures
        owe_sum(h, i) <= i,
    decreases i,
{
    if i > 0 {
        owe_sum_le(h, (i - 1) as nat);
    }
}

pub proof fn owe_sum_ge(h: Map<nat, Pos>, k: nat, i: nat)
    requires
        k < i,
    ensures
        owe_sum(h, i) >= owe1(h[k]),
        owe_sum(h, i) + 1 <= i + owe1(h[k]),
    decreases i,
{
    if i - 1 > k {
        owe_sum_ge(h, k, (i - 1) as nat);
    } else {
        owe_sum_le(h, (i - 1) as nat);
    }
}

pub proof fn waits_at(h1: Map<nat, Pos>, h2: Map<nat, Pos>, k: nat, i: nat)
    requires
        forall|j: nat| j < i && j != k ==> h1[j] == h2[j],
    ensures
        k < i ==> sleep_sum(h2, i) + sleep1(h1[k]) == sleep_sum(h1, i) + sleep1(h2[k]),
        k < i ==> search_sum(h2, i) + search1(h1[k]) == search_sum(h1, i) + search1(h2[k]),
        k >= i ==> sleep_sum(h2, i) == sleep_sum(h1, i) && search_sum(h2, i) == search_sum(h1, i),
    decreases i,
{
    if i > 0 {
        waits_at(h1, h2, k, (i - 1) as nat);
    }
}

pub proof fn waits_le(h: Map<nat, Pos>, i: nat)
    ensures
        sleep_sum(h, i) <= i,
        search_sum(h, i) <= i,
    decreases i,
{
    if i > 0 {
        waits_le(h, (i - 1) as nat);
    }
}

pub proof fn waits_ge(h: Map<nat, Pos>, k: nat, i: nat)
    requires
        k < i,
    ensures
        sleep_sum(h, i) >= sleep1(h[k]),
        search_sum(h, i) >= search1(h[k]),
    decreases i,
{
    if i - 1 > k {
        waits_ge(h, k, (i - 1) as nat);
    }
}

/// `waiting`の語`v`は、上の32ビットに`sleepers`、下の32ビットに`searching`を持つ。眠ったworkerがいて探すworkerが
/// いないことは、`v`が`2^32`以上で`2^32`で割り切れることである。
pub proof fn decode(v: nat, sleepers: nat, searching: nat)
    requires
        v == sleepers * 0x1_0000_0000 + searching,
        searching < 0x1_0000_0000,
    ensures
        (v >= 0x1_0000_0000 && v % 0x1_0000_0000 == 0) == (sleepers >= 1 && searching == 0),
{
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(
        v as int,
        0x1_0000_0000,
        sleepers as int,
        searching as int,
    );
}

/// runの終わりが欄`j`とそのworkerの位置に求めること。`swept`より前の欄は終わっていて、去るところのworkerも去った
/// workerも、すべての欄が終わった後にだけいる。
pub open spec fn end1(s: SlotG, h: Pos, j: nat, swept: nat, n: nat) -> bool {
    &&& j < swept ==> s.ended
    &&& h is Leaving ==> swept == n
    &&& h is Left ==> swept == n
}

pub open spec fn ends_ok(s: Map<nat, SlotG>, h: Map<nat, Pos>, swept: nat, n: nat, i: nat) -> bool
    decreases i,
{
    i == 0 || (ends_ok(s, h, swept, n, (i - 1) as nat) && end1(
        s[(i - 1) as nat],
        h[(i - 1) as nat],
        (i - 1) as nat,
        swept,
        n,
    ))
}

pub proof fn ends_at(
    s1: Map<nat, SlotG>,
    h1: Map<nat, Pos>,
    s2: Map<nat, SlotG>,
    h2: Map<nat, Pos>,
    k: nat,
    i: nat,
    swept: nat,
    n: nat,
)
    requires
        forall|j: nat| j < i && j != k ==> s1[j] == s2[j] && h1[j] == h2[j],
        ends_ok(s1, h1, swept, n, i),
    ensures
        k < i ==> end1(s1[k], h1[k], k, swept, n),
        k < i && end1(s2[k], h2[k], k, swept, n) ==> ends_ok(s2, h2, swept, n, i),
        k >= i ==> ends_ok(s2, h2, swept, n, i),
    decreases i,
{
    if i > 0 {
        ends_at(s1, h1, s2, h2, k, (i - 1) as nat, swept, n);
    }
}

pub proof fn ends_has(s: Map<nat, SlotG>, h: Map<nat, Pos>, swept: nat, n: nat, i: nat, j: nat)
    requires
        ends_ok(s, h, swept, n, i),
        j < i,
    ensures
        end1(s[j], h[j], j, swept, n),
    decreases i,
{
    if j + 1 < i {
        ends_has(s, h, swept, n, (i - 1) as nat, j);
    }
}

pub proof fn ends_more(s: Map<nat, SlotG>, h: Map<nat, Pos>, swept: nat, n: nat, i: nat)
    requires
        ends_ok(s, h, swept, n, i),
        swept < n,
        s[swept].ended,
    ensures
        ends_ok(s, h, swept + 1, n, i),
    decreases i,
{
    if i > 0 {
        ends_more(s, h, swept, n, (i - 1) as nat);
    }
}

pub open spec fn fill<V>(n: nat, v: V) -> Map<nat, V>
    decreases n,
{
    if n == 0 {
        Map::empty()
    } else {
        fill((n - 1) as nat, v).insert((n - 1) as nat, v)
    }
}

pub proof fn fill_is<V>(n: nat, v: V)
    ensures
        forall|k: nat| #[trigger] fill(n, v).dom().contains(k) <==> k < n,
        forall|k: nat| k < n ==> #[trigger] fill(n, v)[k] == v,
    decreases n,
{
    broadcast use vstd::map::group_map_lemmas;

    if n > 0 {
        let m = fill((n - 1) as nat, v);
        fill_is((n - 1) as nat, v);
        assert forall|k: nat| #[trigger] fill(n, v).dom().contains(k) <==> k < n by {
            assert(m.dom().contains(k) <==> k < n - 1);
        }
        assert forall|k: nat| k < n implies #[trigger] fill(n, v)[k] == v by {
            if k < n - 1 {
                assert(m[k] == v);
            }
        }
    }
}

pub proof fn rest_after_remove<V>(m0: Map<nat, V>, m1: Map<nat, V>, i: nat, n: nat, v: V)
    requires
        m1 == m0.remove(i),
        forall|k: nat| i <= k < n ==> (#[trigger] m0.dom().contains(k)) && m0[k] == v,
    ensures
        forall|k: nat| i + 1 <= k < n ==> (#[trigger] m1.dom().contains(k)) && m1[k] == v,
{
    broadcast use vstd::map::group_map_lemmas;

    assert forall|k: nat| i + 1 <= k < n implies (#[trigger] m1.dom().contains(k)) && m1[k]
        == v by {
        assert(m0.dom().contains(k));
        assert(k != i);
        assert(m0.remove(i).dom().contains(k));
        assert(m0.remove(i)[k] == m0[k]);
    }
}

pub proof fn fresh_sums(s: Map<nat, SlotG>, h: Map<nat, Pos>, i: nat)
    requires
        forall|k: nat| k < i ==> !(#[trigger] s[k]).sleeping && h[k] is Work,
    ensures
        run_sum(s, h, i) == i,
        owe_sum(h, i) == 0,
        sleep_sum(h, i) == 0,
        search_sum(h, i) == 0,
    decreases i,
{
    if i > 0 {
        fresh_sums(s, h, (i - 1) as nat);
    }
}

pub proof fn fresh_ends(s: Map<nat, SlotG>, h: Map<nat, Pos>, n: nat, i: nat)
    requires
        forall|k: nat| k < i ==> (#[trigger] h[k]) is Work,
    ensures
        ends_ok(s, h, 0, n, i),
    decreases i,
{
    if i > 0 {
        fresh_ends(s, h, n, (i - 1) as nat);
    }
}

/// どれかの位置の次の効果が`WakeZero`である。
pub open spec fn owing_any(h: Map<nat, Pos>, n: nat) -> bool {
    exists|k: nat| k < n && owes(#[trigger] h[k])
}

/// `k`のほかは同じ位置で、`k`が`WakeZero`を負っていたならまだ負っている。
pub proof fn owing_kept(h1: Map<nat, Pos>, h2: Map<nat, Pos>, k: nat, n: nat)
    requires
        forall|j: nat| j < n && j != k ==> h1[j] == h2[j],
        owes(h1[k]) ==> owes(h2[k]),
    ensures
        owing_any(h1, n) ==> owing_any(h2, n),
{
    if owing_any(h1, n) {
        let w = choose|w: nat| w < n && owes(#[trigger] h1[w]);
        assert(owes(h2[w]));
    }
}

/// `k`のほかは同じ位置で、`k`の位置が`t`を起こす相手として持っていなかったなら、`t`を持つ位置はまだある。
pub proof fn carried_kept(h1: Map<nat, Pos>, h2: Map<nat, Pos>, k: nat, n: nat)
    requires
        forall|j: nat| j < n && j != k ==> h1[j] == h2[j],
    ensures
        forall|t: nat| #[trigger] carried(h1, n, t) && !carries(h1[k], t) ==> carried(h2, n, t),
{
    assert forall|t: nat| #[trigger] carried(h1, n, t) && !carries(h1[k], t) implies carried(
        h2,
        n,
        t,
    ) by {
        let p = choose|p: nat| p < n && #[trigger] carries(h1[p], t);
        assert(carries(h2[p], t));
    }
}

/// `WakeZero`を負う位置があれば`owed`は0でない。
pub proof fn owing_counts(h: Map<nat, Pos>, n: nat)
    requires
        owing_any(h, n),
    ensures
        owe_sum(h, n) >= 1,
{
    let w = choose|w: nat| w < n && owes(#[trigger] h[w]);
    owe_sum_ge(h, w, n);
}

/// 何も持たないworker `k`が欄`j`のdeckの段`lv`の仕事を取る: `j`の`lent`に`lv`から`k`への組が載り、`held[k]`が
/// `(j, lv)`になり、今の時刻を受け取る。`k`は取る形 (`Roam`か走査) にあるので眠った形になく、`k`の仕事を持つworkerは
/// いない。`j`のdeckには載った段があるので、`j`は`Roam`から入った位置にない。
pub proof fn lend_kept(pre: proto::State, post: proto::State, k: nat, j: nat, lv: nat)
    requires
        pre.invariant(),
        k < pre.n,
        j < pre.n,
        k != j,
        roaming(pre.hands[k]),
        !parked(k, pre.hands[k]),
        pre.held[k] is None,
        post.n == pre.n,
        post.held == pre.held.insert(k, Some((j, lv))),
        post.stamp == pre.stamp.insert(k, pre.tick),
        post.tick == pre.tick + 1,
        post.slots.dom() == pre.slots.dom(),
        forall|i: nat| i != j ==> post.slots[i] == pre.slots[i],
        post.slots[j] == (SlotG {
            spare: pre.slots[j].spare.insert(lv),
            lent: pre.slots[j].lent.insert(lv, k),
            ..pre.slots[j]
        }),
        pre.deck[j].top < pre.deck[j].bottom,
        lv == pre.deck[j].top,
        forall|i: nat| i < pre.n && i != k ==> post.hands[i] == pre.hands[i],
    ensures
        post.holders(),
        post.lenders(),
        post.stamps(),
        post.joiners(),
        post.roams(),
{
    assert(!pre.slots[k].sleeping);
    assert(pre.slots[k].lent.len() == 0);
    assert(!pre.slots[j].lent.dom().contains(lv));
    assert(!roaming(pre.hands[j]) && !pre.slots[j].sleeping) by {
        assert(deck_agrees(pre.deck[j], pre.fork[j]));
    }
    assert forall|u: nat|
        #![trigger pre.held[u]]
        u < pre.n && pre.held[u] is Some implies pre.held[u]->Some_0.0 != k by {
        if pre.held[u]->Some_0.0 == k {
            vstd::set::lemma_set_contains_len(pre.slots[k].lent.dom(), pre.held[u]->Some_0.1);
        }
    }
    assert forall|t: nat| #![trigger post.held[t]] t < post.n && post.held[t] is Some implies {
        let (o, x) = post.held[t]->Some_0;
        &&& o < post.n
        &&& post.slots[o].lent.dom().contains(x)
        &&& post.slots[o].lent[x] == t
        &&& !post.slots[t].sleeping
        &&& post.stamp.dom().contains(t)
        &&& post.stamp[t] < post.tick
    } by {
        if t != k {
            assert(pre.held[t] is Some);
        }
    }
    assert forall|u: nat, o: nat|
        #![trigger post.held[u], post.held[o]]
        u < post.n && post.held[u] is Some && post.held[u]->Some_0.0 == o
            && post.held[o] is Some implies post.stamp[o] < post.stamp[u] by {
        if u != k {
            assert(pre.held[u] is Some);
            assert(o != k);
            assert(pre.held[o] is Some);
        } else {
            assert(pre.held[j] is Some);
        }
    }
    assert forall|o: nat, x: nat|
        #![trigger post.slots[o].lent.dom().contains(x)]
        o < post.n && post.slots[o].lent.dom().contains(x) implies post.slots[o].lent[x] < post.n
        && post.held[post.slots[o].lent[x]] == Some((o, x)) by {
        if o != j || x != lv {
            assert(pre.slots[o].lent.dom().contains(x));
            assert(pre.held[pre.slots[o].lent[x]] == Some((o, x)));
        }
    }
    assert forall|i: nat|
        #![trigger post.hands[i]]
        i < post.n && roaming(post.hands[i]) implies post.slots[i].lent.len() == 0 by {
        if i == j {
            assert(!roaming(pre.hands[j]));
        }
    }
}

/// 位置だけが`k`で変わる: 新しい位置が`Roam`から空きの手順に入った位置なら、前もそうであったか、`k`は何も出して
/// いない。
pub proof fn hands_kept(pre: proto::State, post: proto::State, k: nat)
    requires
        pre.invariant(),
        k < pre.n,
        post.n == pre.n,
        post.slots == pre.slots,
        post.held == pre.held,
        post.stamp == pre.stamp,
        post.tick == pre.tick,
        forall|i: nat| i < pre.n && i != k ==> post.hands[i] == pre.hands[i],
        roaming(post.hands[k]) ==> roaming(pre.hands[k]) || pre.slots[k].lent.len() == 0,
    ensures
        post.holders(),
        post.lenders(),
        post.stamps(),
        post.joiners(),
        post.roams(),
{
    assert forall|i: nat|
        #![trigger post.hands[i]]
        i < post.n && roaming(post.hands[i]) implies post.slots[i].lent.len() == 0 by {
        if i != k {
            assert(roaming(pre.hands[i]));
        }
    }
}

/// 値を積んでも、`x`のある並びには`x`が残る。
pub proof fn pushed_keeps<A>(q: Seq<A>, b: A, x: A)
    ensures
        q.contains(x) ==> q.push(b).contains(x),
{
    if q.contains(x) {
        let i = choose|i: int| 0 <= i < q.len() && q[i] == x;
        assert(q.push(b)[i] == x);
    }
}

/// 値を積んだ並びにある値は、前の並びにあるか、積んだ値である。
pub proof fn pushed_has<A>(q: Seq<A>, b: A)
    ensures
        forall|x: A| #[trigger] q.push(b).contains(x) <==> q.contains(x) || x == b,
{
    assert forall|x: A| #[trigger] q.push(b).contains(x) <==> q.contains(x) || x == b by {
        pushed_keeps(q, b, x);
        if q.push(b).contains(x) && x != b {
            let i = choose|i: int| 0 <= i < q.push(b).len() && q.push(b)[i] == x;
            assert(i < q.len());
            assert(q[i] == x);
        }
        if x == b {
            assert(q.push(b)[q.len() as int] == b);
        }
    }
}

/// `at`番目を除いた並びにある値は、`at`番目でない位置にある値である。`once`の並びから`Some`の値を除くと、その値は
/// もうない。
pub proof fn removed_has(q: Seq<Option<nat>>, at: int)
    requires
        0 <= at < q.len(),
        once(q),
        q[at] is Some,
    ensures
        forall|x: Option<nat>| #[trigger] q.remove(at).contains(x) <==> q.contains(x) && x != q[at],
        once(q.remove(at)),
{
    q.remove_ensures(at);
    let r = q.remove(at);
    assert forall|x: Option<nat>| #[trigger] r.contains(x) <==> q.contains(x) && x != q[at] by {
        if r.contains(x) {
            let i = choose|i: int| 0 <= i < r.len() && r[i] == x;
            if i < at {
                assert(q[i] == x);
            } else {
                assert(q[i + 1] == x);
            }
        }
        if q.contains(x) && x != q[at] {
            let i = choose|i: int| 0 <= i < q.len() && q[i] == x;
            if i < at {
                assert(r[i] == x);
            } else {
                assert(i != at);
                assert(r[i - 1] == x);
            }
        }
    }
    assert forall|a: int, b: int|
        0 <= a < r.len() && 0 <= b < r.len() && a != b && (#[trigger] r[a]) is Some implies r[a]
        != #[trigger] r[b] by {
        let a1 = if a < at {
            a
        } else {
            a + 1
        };
        let b1 = if b < at {
            b
        } else {
            b + 1
        };
        assert(r[a] == q[a1]);
        assert(r[b] == q[b1]);
    }
}

/// 送られた`Joined`: 段`lv`は`lent`から降り、受け箱に`lv`の`Joined`が載る。
pub proof fn levels_sent(
    spare: Set<nat>,
    lent: Map<nat, nat>,
    joined: Seq<Option<nat>>,
    top: nat,
    lv: nat,
)
    requires
        levels(spare, lent, joined, top),
        lent.dom().contains(lv),
    ensures
        levels(spare, lent.remove(lv), joined.push(Some(lv)), top),
{
    pushed_has(joined, Some(lv));
    let q = joined.push(Some(lv));
    assert(!joined.contains(Some(lv)));
    assert forall|a: int, b: int|
        0 <= a < q.len() && 0 <= b < q.len() && a != b && (#[trigger] q[a]) is Some implies q[a]
        != #[trigger] q[b] by {
        if a == joined.len() {
            assert(joined[b] == q[b]);
            assert(joined.contains(q[b]));
        } else if b == joined.len() {
            assert(joined[a] == q[a]);
            assert(joined.contains(q[a]));
        } else {
            assert(joined[a] == q[a]);
            assert(joined[b] == q[b]);
        }
    }
    assert forall|i: nat|
        #![trigger lent.remove(lv).dom().contains(i)]
        #![trigger q.contains(Some(i))]
        i < top implies lent.remove(lv).dom().contains(i) || q.contains(Some(i)) by {
        assert(lent.dom().contains(i) || joined.contains(Some(i)));
    }
}

/// 知らせ`None`を積んでも、盗まれた段は変わらない。
pub proof fn levels_none(spare: Set<nat>, lent: Map<nat, nat>, joined: Seq<Option<nat>>, top: nat)
    requires
        levels(spare, lent, joined, top),
    ensures
        levels(spare, lent, joined.push(None), top),
{
    pushed_has(joined, None);
    let q = joined.push(None);
    assert forall|a: int, b: int|
        0 <= a < q.len() && 0 <= b < q.len() && a != b && (#[trigger] q[a]) is Some implies q[a]
        != #[trigger] q[b] by {
        assert(a != joined.len());
        assert(joined[a] == q[a]);
        if b != joined.len() {
            assert(joined[b] == q[b]);
        }
    }
    assert forall|i: nat|
        #![trigger lent.dom().contains(i)]
        #![trigger q.contains(Some(i))]
        i < top implies lent.dom().contains(i) || q.contains(Some(i)) by {
        assert(lent.dom().contains(i) || joined.contains(Some(i)));
    }
}

/// 盗まれた最も新しい段`top - 1`の`Joined`を受け箱の`at`番目から取り、段を片付ける。
pub proof fn levels_taken(
    spare: Set<nat>,
    lent: Map<nat, nat>,
    joined: Seq<Option<nat>>,
    top: nat,
    at: int,
)
    requires
        levels(spare, lent, joined, top),
        top >= 1,
        0 <= at < joined.len(),
        joined[at] == Some((top - 1) as nat),
    ensures
        levels(spare.remove((top - 1) as nat), lent, joined.remove(at), (top - 1) as nat),
{
    let lv = (top - 1) as nat;
    assert(joined.contains(Some(lv)));
    removed_has(joined, at);
    assert forall|i: nat|
        #![trigger lent.dom().contains(i)]
        #![trigger joined.remove(at).contains(Some(i))]
        i < lv implies lent.dom().contains(i) || joined.remove(at).contains(Some(i)) by {
        assert(lent.dom().contains(i) || joined.contains(Some(i)));
    }
}

/// 段`top`が盗まれる: 段は`spare`に入り、取ったworker `k`への`lent`の鍵になる。
pub proof fn levels_stolen(
    spare: Set<nat>,
    lent: Map<nat, nat>,
    joined: Seq<Option<nat>>,
    top: nat,
    k: nat,
)
    requires
        levels(spare, lent, joined, top),
    ensures
        levels(spare.insert(top), lent.insert(top, k), joined, top + 1),
        !lent.dom().contains(top),
{
    assert forall|i: nat|
        #![trigger lent.insert(top, k).dom().contains(i)]
        #![trigger joined.contains(Some(i))]
        i < top + 1 implies lent.insert(top, k).dom().contains(i) || joined.contains(Some(i)) by {
        if i < top {
            assert(lent.dom().contains(i) || joined.contains(Some(i)));
        }
    }
}

/// worker `h`が、持つ欄`t`の段`lv`の仕事の`Joined`を送る: `lv`は`t`の`lent`から降り、`h`は何も持たなくなる。
/// 受け箱には`lv`の`Joined`が1つ積まれる。
pub proof fn joined_kept(pre: proto::State, post: proto::State, h: nat, t: nat, lv: nat)
    requires
        pre.invariant(),
        t < pre.n,
        pre.held.dom().contains(h),
        pre.held[h] == Some((t, lv)),
        post.n == pre.n,
        post.held == pre.held.insert(h, None),
        post.stamp == pre.stamp,
        post.tick == pre.tick,
        post.slots.dom() == pre.slots.dom(),
        forall|i: nat| i != t ==> post.slots[i] == pre.slots[i],
        post.slots[t] == (SlotG {
            sleeping: false,
            woken: post.slots[t].woken,
            inbox: pre.slots[t].inbox + 1,
            joined: pre.slots[t].joined.push(Some(lv)),
            lent: pre.slots[t].lent.remove(lv),
            ..pre.slots[t]
        }),
        post.hands == pre.hands,
    ensures
        post.holders(),
        post.lenders(),
        post.stamps(),
        post.joiners(),
        post.roams(),
{
    assert(h < pre.n);
    assert(pre.slots[t].lent.dom().contains(lv));
    assert(pre.slots[t].lent[lv] == h);
    vstd::set::lemma_set_contains_len(pre.slots[t].lent.dom(), lv);
    vstd::set::lemma_set_remove_len(pre.slots[t].lent.dom(), lv);
    assert(post.slots[t].joined[pre.slots[t].joined.len() as int] == Some(lv));
    pushed_keeps(pre.slots[t].joined, Some(lv), Some(pre.slots[t].want));
    assert forall|u: nat| #![trigger post.held[u]] u < post.n && post.held[u] is Some implies {
        let (o, x) = post.held[u]->Some_0;
        &&& o < post.n
        &&& post.slots[o].lent.dom().contains(x)
        &&& post.slots[o].lent[x] == u
        &&& !post.slots[u].sleeping
        &&& post.stamp.dom().contains(u)
        &&& post.stamp[u] < post.tick
    } by {
        assert(pre.held[u] is Some);
        let (o, x) = pre.held[u]->Some_0;
        assert(pre.slots[o].lent[x] == u);
    }
    assert forall|o: nat, x: nat|
        #![trigger post.slots[o].lent.dom().contains(x)]
        o < post.n && post.slots[o].lent.dom().contains(x) implies post.slots[o].lent[x] < post.n
        && post.held[post.slots[o].lent[x]] == Some((o, x)) by {
        assert(pre.slots[o].lent.dom().contains(x));
        assert(pre.held[pre.slots[o].lent[x]] == Some((o, x)));
    }
    assert forall|u: nat, o: nat|
        #![trigger post.held[u], post.held[o]]
        u < post.n && post.held[u] is Some && post.held[u]->Some_0.0 == o
            && post.held[o] is Some implies post.stamp[o] < post.stamp[u] by {
        assert(pre.held[u] is Some);
        assert(pre.held[o] is Some);
    }
}

tokenized_state_machine!{ proto {
    fields {
        #[sharding(constant)]
        pub n: nat,
        /// 分かれた席のメインのworker。なければ0である。
        #[sharding(constant)]
        pub mw: nat,
        /// runは仮想の時計で動く。
        #[sharding(constant)]
        pub virt: bool,
        #[sharding(variable)]
        pub running: nat,
        #[sharding(variable)]
        pub waiting: Waiting,
        #[sharding(variable)]
        pub owed: nat,
        /// メインのworkerの`Park`がrunの外の待ちを持つ。
        #[sharding(variable)]
        pub holds: bool,
        /// 各欄の開いた一覧の長さとして書いたもの。
        #[sharding(map)]
        pub listed: Map<nat, nat>,
        #[sharding(map)]
        pub slots: Map<nat, SlotG>,
        /// 眠りの集合の並び。`pop`は末尾を取る。
        #[sharding(variable)]
        pub set: Seq<nat>,
        #[sharding(map)]
        pub hands: Map<nat, Pos>,
        /// 取ったjoinの仕事: 取ったworkerから、仕事を出したworkerとその段へ。持つworkerはそれを項として動かし、終わりの
        /// `Joined`をまだ送っていない。
        #[sharding(map)]
        pub held: Map<nat, Option<(nat, nat)>>,
        /// 各workerのdeckの語。
        #[sharding(map)]
        pub deck: Map<nat, DeckG>,
        /// 各workerのkit。
        #[sharding(map)]
        pub fork: Map<nat, ForkG>,
        /// worker 0が0を読んだ最後の`Count`から、worker 0のほかのworkerはみな眠った形のままである。
        #[sharding(not_tokenized)]
        pub calm: bool,
        /// 最後の`Own`が`running`を読んだときの`calm`。
        #[sharding(not_tokenized)]
        pub calm1: bool,
        /// 最後の`Own`が`running`を読んだとき、どれかの位置が`WakeZero`を負っていた。
        #[sharding(not_tokenized)]
        pub owing1: bool,
        /// 最後の`Own`が`running`を読んだときの欄。
        #[sharding(not_tokenized)]
        pub slots1: Map<nat, SlotG>,
        /// 最後の`Own`が`running`を読んだときの位置。
        #[sharding(not_tokenized)]
        pub hands1: Map<nat, Pos>,
        /// 最後の`Own`が`running`を読んだときのdeckの語。
        #[sharding(not_tokenized)]
        pub deck1: Map<nat, DeckG>,
        /// 最後の`Own`が自分の欄を読んだとき、worker 0の受け箱に知らせがあった。
        #[sharding(not_tokenized)]
        pub inbox0: bool,
        /// どれかのworkerがループを出た。
        #[sharding(not_tokenized)]
        pub gone: bool,
        /// 持つworkerがjoinの仕事を取った時刻。
        #[sharding(not_tokenized)]
        pub stamp: Map<nat, nat>,
        /// 次に取る仕事の時刻。
        #[sharding(not_tokenized)]
        pub tick: nat,
        /// 欄`0..swept`は終わっている。増えるだけである。
        #[sharding(variable)]
        pub swept: nat,
    }

    pub open spec fn owing(&self) -> bool {
        owing_any(self.hands, self.n)
    }

    #[invariant]
    pub fn shape(&self) -> bool {
        &&& self.n >= 1
        &&& forall|k: nat| self.slots.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| self.listed.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| self.hands.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| self.held.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| self.deck.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| self.fork.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| self.slots1.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| self.hands1.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| k < self.n ==> typed(k, #[trigger] self.hands[k], self.virt)
    }

    #[invariant]
    pub fn counts(&self) -> bool {
        &&& self.running == run_sum(self.slots, self.hands, self.n)
        &&& self.owed == owe_sum(self.hands, self.n)
    }

    #[invariant]
    pub fn waits(&self) -> bool {
        &&& self.waiting.sleepers == sleep_sum(self.hands, self.n)
        &&& self.waiting.searching == search_sum(self.hands, self.n)
    }

    /// 眠りの集合には同じworkerが2度載らず、載ったworkerは`Enlist`から`Delist`までの位置にある。
    #[invariant]
    pub fn members(&self) -> bool {
        &&& crate::sleepers::distinct(self.set)
        &&& forall|i: int| 0 <= i < self.set.len() ==> (#[trigger] self.set[i]) < self.n && enrolled(
            self.hands[self.set[i]],
        )
    }

    /// 起こされなければ眠る形の取る側のworkerと、探索の後に集合に載り直して眠りの走査に入る前の取る側のworkerは、
    /// 眠りの集合に載っているか、取り出されて誰かがそれを起こす相手として持つか、もう起こされている (`woken`)。
    /// 受け箱は見ない (`doomed`)。
    #[invariant]
    pub fn popped(&self) -> bool {
        forall|t: nat|
            #![trigger self.hands[t]]
            #![trigger self.slots[t]]
            t < self.n && taker(self.mw, t) && (doomed(self.hands[t], self.slots[t]) || rescanning(
                self.hands[t],
            )) ==> self.set.contains(t) || self.slots[t].woken || carried(self.hands, self.n, t)
    }

    /// 次の効果が`Wake`の位置は起こす相手 (`Carry`) を持つ。`Wake`を答えるのは何かを取り出した`pass_on`だけである。
    #[invariant]
    pub fn wakes(&self) -> bool {
        forall|p: nat|
            p < self.n && (#[trigger] self.hands[p]) is Idle && self.hands[p]->Idle_e
                == idle::Effect::Wake ==> self.hands[p]->Idle_sub is Carry
    }

    /// 起こす相手 (`Carry`) は欄の番号で、持つworker自身ではない。`pass_on`は集合に載ったworkerを取り出し、集合に
    /// 載るのは`Enlist`から`Delist`までの位置だけなので、受け渡しを行うworkerは載っていない。
    #[invariant]
    pub fn carriers(&self) -> bool {
        forall|p: nat|
            p < self.n && (#[trigger] self.hands[p]) is Idle && self.hands[p]->Idle_sub is Carry ==> {
                &&& self.hands[p]->Idle_sub->Carry_t < self.n
                &&& self.hands[p]->Idle_sub->Carry_t != p
            }
    }

    /// 走査の始めの欄は走査するworkerのものでない欄である。`order`はこれを前提にする。
    #[invariant]
    pub fn scans(&self) -> bool {
        forall|k: nat|
            k < self.n && (#[trigger] self.hands[k]) is Idle && self.hands[k]->Idle_sub is Scan ==> {
                &&& self.hands[k]->Idle_sub->Scan_start < self.n
                &&& self.hands[k]->Idle_sub->Scan_start != k
            }
    }

    /// 開いた一覧にセルの仕事があるかdeckにforkが載った欄`j`について、`j`が取る側で眠った形にないか、`j`が起こしを運ぶか (出す呼び出しの中で
    /// 積んだ後、受け渡しを決めて行う前、`Carry`を持つ)、`j`のほかに`j`の仕事をまだ取りうる取る側のworkerがいる。
    /// メインのworkerは自分の一覧を見ずに眠るので、その一覧を守るのは出すことの`waiting`の読みである。ループを
    /// 出たworkerを除かないのは、それが眠った形になく、取りうる側に数えても不変条件が保たれるからで、主張がそれを除く。
    #[invariant]
    pub fn guard(&self) -> bool {
        forall|j: nat|
            #![trigger self.slots[j]]
            j < self.n && (self.slots[j].open > 0 || self.deck[j].top < self.deck[j].bottom) ==> {
                ||| taker(self.mw, j) && !self.slots[j].sleeping
                ||| carrying(self.hands[j])
                ||| rescued(self.mw, self.n, self.hands, self.slots, j)
            }
    }

    /// `listed`は各欄の開いた一覧の長さに等しい。
    #[invariant]
    pub fn lengths(&self) -> bool {
        forall|k: nat|
            #![trigger self.listed[k]]
            #![trigger self.slots[k]]
            k < self.n ==> self.listed[k] == self.slots[k].open
    }

    /// 眠った形のworkerは眠れる位置にあり、起こされておらず、受け箱は空である。取る側の開いた一覧も空である。
    #[invariant]
    pub fn asleep(&self) -> bool {
        forall|k: nat| k < self.n && (#[trigger] self.slots[k]).sleeping ==> {
            &&& parked(k, self.hands[k])
            &&& !self.slots[k].ended
            &&& !self.slots[k].woken
            &&& self.slots[k].inbox == 0
            &&& taker(self.mw, k) ==> self.slots[k].open == 0
        }
    }

    /// 時計の止め: worker 0が時計を持つ間、ほかのworkerはみな休んでいる。
    #[invariant]
    pub fn hold_rests(&self) -> bool {
        &&& self.slots[0].advancing <==> holding(self.hands[0])
        &&& holding(self.hands[0]) ==> self.virt
        &&& holding(self.hands[0]) ==> forall|k: nat|
            0 < k < self.n ==> resting(#[trigger] self.hands[k]) || self.hands[k] is Left
    }

    #[invariant]
    pub fn calm_means(&self) -> bool {
        self.calm ==> forall|k: nat| 0 < k < self.n ==> (#[trigger] self.slots[k]).sleeping
            || self.hands[k] is Left
    }

    /// 欄の`left`は、位置が`Left`であることに等しい。
    #[invariant]
    pub fn left_means(&self) -> bool {
        forall|k: nat| k < self.n ==> ((#[trigger] self.slots[k]).left <==> self.hands[k] is Left)
    }

    /// joinで待つworkerは、眠った形になく、ループを出ていない。
    #[invariant]
    pub fn join(&self) -> bool {
        forall|k: nat| k < self.n && (#[trigger] self.slots[k]).joining ==> {
            &&& !self.slots[k].sleeping
            &&& !self.slots[k].ended
            &&& !(self.hands[k] is Left)
        }
    }

    /// `Count`の後の判定のworker 0は、ほかのworkerがみな眠った形のままでいるか (`calm`)、いずれ起こされる: `running`に
    /// 数えられたworkerが眠るときは、`running`を0にした者が`WakeZero`を負う。そうでなければ、worker 0はもう眠った形に
    /// ないか、どれかのworkerがループを出た。
    #[invariant]
    pub fn rouse(&self) -> bool {
        let h = self.hands[0];
        h is Verdict && h->Verdict_e != verdict::Effect::Count ==> self.calm || self.running >= 1
            || self.owing() || !self.slots[0].sleeping || self.gone
    }

    #[invariant]
    pub fn trace(&self) -> bool {
        let h = self.hands[0];
        let w = self.slots[0].woken;
        &&& counted(h) ==> self.calm || self.running >= 1 || self.owing() || w
        &&& h is Verdict && h->Verdict_sub == (VSub::OwnA { zero: true }) ==> self.calm1
            || self.owing() || w
        &&& both_zero(h) ==> self.calm1 || w
        &&& quiet(h) ==> self.calm1
        &&& decided(h) ==> self.calm1
    }

    #[invariant]
    pub fn trace1(&self) -> bool {
        let h = self.hands[0];
        let w = self.slots[0].woken;
        &&& h is Verdict && h->Verdict_sub == (VSub::OwnA { zero: true }) ==> (self.owing1
            ==> self.owing() || w)
        &&& both_zero(h) ==> (self.owing1 ==> w)
        &&& quiet(h) ==> !self.owing1
        &&& decided(h) ==> !self.owing1
    }

    /// `Count`の後、ほかのworkerがみな眠った形のままなら、`Lists`が読み終えた欄の一覧は空で、`Lists`の後はどの一覧も
    /// 空である。
    #[invariant]
    pub fn lists(&self) -> bool {
        let h = self.hands[0];
        &&& self.calm && h is Verdict && h->Verdict_e == verdict::Effect::Lists && !lists_any(
            h->Verdict_sub,
        ) ==> forall|j: nat| j < lists_next(h->Verdict_sub) ==> (#[trigger] self.slots[j]).open == 0
        &&& self.calm && counted(h) && h->Verdict_e != verdict::Effect::Lists ==> forall|j: nat|
            j < self.n ==> (#[trigger] self.slots[j]).open == 0
    }

    /// `Own`が`running`を0と読み、そのとき`calm`で、`WakeZero`を負う者がいなかったなら、そのときrunは休んでいた。
    /// 判定が`Own`の後にrunを終えるか時計を進めると決めたなら、`Own`が自分の欄を読んだときworker 0の受け箱は空だった。
    #[invariant]
    pub fn at_t1(&self) -> bool {
        let h = self.hands[0];
        &&& read_zero(h) && self.calm1 && !self.owing1 ==> rested(self.n, self.slots1, self.hands1)
        &&& decided(h) ==> rested(self.n, self.slots1, self.hands1)
        &&& h is Verdict && h->Verdict_sub is Owned ==> self.inbox0 == h->Verdict_sub->Owned_inbox
        &&& decided(h) ==> !self.inbox0
    }

    /// joinの仕事を持つworkerは、仕事を出したworkerの`lent`にその段で載り、眠った形になく、取った時刻は
    /// `tick`より前である。
    #[invariant]
    pub fn holders(&self) -> bool {
        forall|t: nat|
            #![trigger self.held[t]]
            t < self.n && self.held[t] is Some ==> {
                let (o, lv) = self.held[t]->Some_0;
                &&& o < self.n
                &&& self.slots[o].lent.dom().contains(lv)
                &&& self.slots[o].lent[lv] == t
                &&& !self.slots[t].sleeping
                &&& self.stamp.dom().contains(t)
                &&& self.stamp[t] < self.tick
            }
    }

    /// `lent`に載った段の仕事は、そこに書かれたworkerが持つ。
    #[invariant]
    pub fn lenders(&self) -> bool {
        forall|o: nat, lv: nat|
            #![trigger self.slots[o].lent.dom().contains(lv)]
            o < self.n && self.slots[o].lent.dom().contains(lv) ==> self.slots[o].lent[lv] < self.n
                && self.held[self.slots[o].lent[lv]] == Some((o, lv))
    }

    /// 仕事を持つworkerの仕事を持つworkerは、それより後に取った。
    #[invariant]
    pub fn stamps(&self) -> bool {
        forall|u: nat, o: nat|
            #![trigger self.held[u], self.held[o]]
            u < self.n && self.held[u] is Some && self.held[u]->Some_0.0 == o && self.held[o] is Some
                ==> self.stamp[o] < self.stamp[u]
    }

    /// joinで待つworkerが待つ仕事は、ほかのworkerが持つか、その`Joined`が受け箱にある。
    #[invariant]
    pub fn joiners(&self) -> bool {
        forall|k: nat|
            #![trigger self.slots[k].joining]
            k < self.n && self.slots[k].joining ==> self.slots[k].lent.dom().contains(
                self.slots[k].want,
            ) || self.slots[k].joined.contains(Some(self.slots[k].want))
    }

    /// `Roam`から空きの手順に入ったworkerは、ほかのworkerが持つforkがない。forkを持たないことは`rests`が言う。
    #[invariant]
    pub fn roams(&self) -> bool {
        forall|k: nat|
            #![trigger self.hands[k]]
            k < self.n && roaming(self.hands[k]) ==> self.slots[k].lent.len() == 0
    }

    /// deckの語とkitは合う (`deck_agrees`)。
    #[invariant]
    pub fn agree(&self) -> bool {
        forall|k: nat|
            #![trigger self.deck[k]]
            #![trigger self.fork[k]]
            k < self.n ==> deck_agrees(self.deck[k], self.fork[k])
    }

    /// kitと欄のセルは同じで、載った段のセルはその段のセルである (`deck_cells`)。
    #[invariant]
    pub fn cells(&self) -> bool {
        forall|k: nat|
            #![trigger self.deck[k]]
            #![trigger self.fork[k]]
            k < self.n ==> deck_cells(self.deck[k], self.fork[k], self.slots[k].cells)
    }

    /// 盗まれた段は、片付くまで欄の`spare`にあり、ちょうど1つの`lent`の鍵か`Joined`の段である (`levels`)。
    #[invariant]
    pub fn stolen(&self) -> bool {
        forall|k: nat|
            #![trigger self.slots[k]]
            #![trigger self.deck[k]]
            k < self.n ==> levels(
                self.slots[k].spare,
                self.slots[k].lent,
                self.slots[k].joined,
                self.deck[k].top,
            )
    }

    /// joinで待つworkerは、最も新しいforkを負っていて、待つ段はそのforkの段である。
    #[invariant]
    pub fn owes(&self) -> bool {
        forall|k: nat|
            #![trigger self.slots[k]]
            k < self.n && self.slots[k].joining ==> self.fork[k].owing && self.slots[k].want
                == self.fork[k].depth
    }

    /// 眠った形のworkerと`Roam`から入った位置のworker (worker 0の判定を含む) は、forkを持たず、何も負わない。
    #[invariant]
    pub fn rests(&self) -> bool {
        forall|k: nat|
            #![trigger self.hands[k]]
            #![trigger self.slots[k]]
            k < self.n && (self.slots[k].sleeping || roaming(self.hands[k]) || self.hands[k] is Verdict)
                ==> self.fork[k].depth == 0 && !self.fork[k].owing
    }

    /// `Own`が`running`を読んだ時点t1で眠った形にあったworkerのdeckの語は、t1で空だった。t1での`rests`と`agree`に
    /// あたる。
    #[invariant]
    pub fn rests1(&self) -> bool {
        forall|k: nat|
            #![trigger self.slots1[k]]
            #![trigger self.deck1[k]]
            k < self.n && self.slots1[k].sleeping ==> self.deck1[k].top == 0 && self.deck1[k].bottom
                == 0
    }

    /// runの終わり: 欄`0..swept`は終わっていて、去るところのworkerも去ったworkerも、すべての欄が終わった後にだけいる。
    /// 欄ごとの量化でなく再帰の述語`ends_ok`で書くのは、証明の費用を抑えるためである (docs/implementation/testing.mdの
    /// 「`eml_steps`の検証」)。
    #[invariant]
    pub fn ends(&self) -> bool {
        &&& self.swept <= self.n
        &&& ends_ok(self.slots, self.hands, self.swept, self.n, self.n)
    }

    init!{
        initialize(n: nat, mw: nat, virt: bool) {
            require n >= 1;
            init n = n;
            init mw = mw;
            init virt = virt;
            init running = n;
            init waiting = Waiting { sleepers: 0, searching: 0 };
            init owed = 0;
            init holds = false;
            init listed = fill(n, 0nat);
            init slots = fill(n, fresh_slot());
            init set = Seq::empty();
            init hands = fill(n, Pos::Work);
            init calm = false;
            init calm1 = false;
            init owing1 = false;
            init slots1 = fill(n, fresh_slot());
            init hands1 = fill(n, Pos::Work);
            init deck1 = fill(n, fresh_deck());
            init inbox0 = false;
            init gone = false;
            init held = fill(n, Option::<(nat, nat)>::None);
            init deck = fill(n, fresh_deck());
            init fork = fill(n, fresh_fork());
            init stamp = Map::empty();
            init tick = 0;
            init swept = 0;
        }
    }

    transition!{
        wake_sleeping(t: nat) {
            remove slots -= [t => let s];
            require s.sleeping;
            update running = pre.running + 1;
            add slots += [t => SlotG { sleeping: false, woken: true, ..s }];
            update calm = pre.calm && t == 0;
        }
    }

    transition!{
        wake_awake(t: nat) {
            remove slots -= [t => let s];
            require !s.sleeping;
            add slots += [t => SlotG { woken: true, ..s }];
        }
    }

    transition!{
        send_sleeping(t: nat) {
            remove slots -= [t => let s];
            require s.sleeping;
            update running = pre.running + 1;
            add slots += [t => SlotG {
                sleeping: false,
                woken: true,
                inbox: s.inbox + 1,
                joined: s.joined.push(None),
                ..s
            }];
            update calm = pre.calm && t == 0;
        }
    }

    transition!{
        send_awake(t: nat) {
            remove slots -= [t => let s];
            require !s.sleeping;
            add slots += [t => SlotG { inbox: s.inbox + 1, joined: s.joined.push(None), ..s }];
        }
    }

    /// worker `h`が、持つjoinの仕事 (段`lv`) の`Joined`を、仕事を出したworker `t`に送り、受け箱に積む。知らせの段は、
    /// 取ったときに記したものである。`t`は眠った形にない: 眠った形のworkerはforkを持たず何も負わないので、その
    /// 仕事をほかのworkerが持つことはない (`lent_has`)。
    transition!{
        send_joined(h: nat, t: nat, lv: nat) {
            remove slots -= [t => let s];
            require !s.sleeping;
            remove held -= [h => Option::Some((t, lv))];
            add slots += [t => SlotG {
                inbox: s.inbox + 1,
                joined: s.joined.push(Some(lv)),
                lent: s.lent.remove(lv),
                ..s
            }];
            add held += [h => Option::<(nat, nat)>::None];
        }
    }

    /// 受け箱を空ける。joinで待つworkerの受け箱は空けない: 待つworkerは受け箱を取らない。forkを持つか負うworkerの
    /// 受け箱も空けない: 盗まれた段の`Joined`を落とさないためである。
    transition!{
        drain(k: nat) {
            remove slots -= [k => let s];
            require !s.joining;
            have fork >= [k => let f];
            require f.depth == 0 && !f.owing;
            add slots += [k => SlotG { inbox: 0, joined: Seq::empty(), ..s }];
        }
    }

    /// `wait_join`で、負っている段の仕事を待つ。眠った形のworkerとループを出たworkerは項を動かしていない。待つのは、
    /// ほかのworkerが持つ仕事だけである。
    transition!{
        join_begin(k: nat) {
            remove slots -= [k => let s];
            have fork >= [k => let f];
            require f.owing;
            require !s.sleeping && !s.left && !s.ended && s.lent.dom().contains(f.depth);
            add slots += [k => SlotG { joining: true, want: f.depth, ..s }];
        }
    }

    transition!{
        join_stop(k: nat) {
            remove slots -= [k => let s];
            add slots += [k => SlotG { joining: false, ..s }];
        }
    }

    /// 受け箱の`at`番目の知らせの、負っている段の仕事の`Joined`を取って、joinの待ちを出る。同じ区間で段を片付ける:
    /// 語の`top`を1つ下げ、段を`spare`から除き、負いを終える。
    transition!{
        join_take(k: nat, at: nat) {
            remove slots -= [k => let s];
            remove fork -= [k => let f];
            require f.owing;
            require s.inbox > 0 && at < s.joined.len() && s.joined[at as int] == Some(f.depth);
            remove deck -= [k => let d];
            add deck += [k => DeckG { top: (d.top - 1) as nat, ..d }];
            add fork += [k => ForkG { owing: false, ..f }];
            add slots += [k => SlotG {
                joining: false,
                inbox: (s.inbox - 1) as nat,
                joined: s.joined.remove(at as int),
                spare: s.spare.remove(f.depth),
                ..s
            }];
        }
    }

    /// 出す呼び出しの前半: 自分の欄の区間でセルの仕事を積み、`listed`を書く。
    transition!{
        push(k: nat) {
            remove listed -= [k => let l];
            remove slots -= [k => let s];
            remove hands -= [k => Pos::Work];
            add listed += [k => s.open + 1];
            add slots += [k => SlotG { open: s.open + 1, ..s }];
            add hands += [k => Pos::Idle {
                pc: entry(k, pre.virt, idle::At::Publish).0,
                e: idle::Effect::Push,
                sub: ISub::Pushed,
            }];
        }
    }

    /// forkの前半: 持ち主が、`Work`で、段`bottom`にforkを載せる。語への1回の`fetch_add`で、位置は`push`と同じく
    /// 積んだ後の`Pushed`になる。
    transition!{
        offer(k: nat) {
            remove hands -= [k => Pos::Work];
            remove fork -= [k => let f];
            require !f.owing && f.depth < f.cells.len();
            remove deck -= [k => let d];
            add deck += [k => DeckG {
                top: d.top,
                bottom: d.bottom + 1,
                ids: d.ids.insert(d.bottom, f.cells[f.depth as int]),
            }];
            add fork += [k => ForkG { depth: f.depth + 1, ..f }];
            add hands += [k => Pos::Idle {
                pc: entry(k, pre.virt, idle::At::Publish).0,
                e: idle::Effect::Push,
                sub: ISub::Pushed,
            }];
        }
    }

    /// 持ち主が最も新しいforkを取り戻す: 語への1回の`fetch_sub`。前の語に載った段がなければ、その段は盗まれていて、
    /// 持ち主はそれを負う。
    transition!{
        pop(k: nat) {
            have hands >= [k => Pos::Work];
            remove fork -= [k => let f];
            require f.depth >= 1 && !f.owing;
            remove deck -= [k => let d];
            add deck += [k => DeckG { bottom: (d.bottom - 1) as nat, ..d }];
            add fork += [k => ForkG { depth: (f.depth - 1) as nat, owing: d.top >= d.bottom, ..f }];
        }
    }

    /// deckに段を1つ足す: 持ち主の欄の区間で、セル`c`をkitと欄に積む。
    transition!{
        grow(k: nat, c: CellId) {
            remove fork -= [k => let f];
            remove slots -= [k => let s];
            add fork += [k => ForkG { cells: f.cells.push(c), ..f }];
            add slots += [k => SlotG { cells: s.cells.push(c), ..s }];
        }
    }

    /// 出す呼び出しの後半: 眠ったworkerがいて探すworkerがいないかを、`waiting`の1回の読みで読む。
    transition!{
        probe(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_sub is Pushed;
            let seen = pre.waiting.sleepers >= 1 && pre.waiting.searching == 0;
            add hands += [k => norm(idle::step_spec(h->Idle_pc, idle::Seen { probe: seen, ..unread() }))];
        }
    }

    /// 持ち主が自分の一覧のセルの仕事を1つ取る (`take_detached`)。位置は使わない。
    transition!{
        take(k: nat) {
            remove listed -= [k => let l];
            remove slots -= [k => let s];
            require s.open > 0;
            add listed += [k => (s.open - 1) as nat];
            add slots += [k => SlotG { open: (s.open - 1) as nat, ..s }];
        }
    }

    transition!{
        inc_sleepers(k: nat) {
            remove hands -= [k => let h];
            require h is Roam || (h is Idle && h->Idle_e == idle::Effect::IncSleepers);
            let pc = if h is Roam { entry(k, pre.virt, idle::At::Idle).0 } else { h->Idle_pc };
            update waiting = Waiting { sleepers: pre.waiting.sleepers + 1, ..pre.waiting };
            add hands += [k => norm(idle::step_spec(pc, unread()))];
        }
    }

    transition!{
        dec_sleepers(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::DecSleepers;
            assert(pre.waiting.sleepers >= 1) by {
                waits_ge(pre.hands, k, pre.n);
            };
            update waiting = Waiting { sleepers: (pre.waiting.sleepers - 1) as nat, ..pre.waiting };
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    transition!{
        inc_searching(k: nat) {
            remove hands -= [k => let h];
            require h is Roam || (h is Idle && h->Idle_e == idle::Effect::IncSearching);
            let pc = if h is Roam { entry(k, pre.virt, idle::At::Search).0 } else { h->Idle_pc };
            update waiting = Waiting { searching: pre.waiting.searching + 1, ..pre.waiting };
            add hands += [k => norm(idle::step_spec(pc, unread()))];
        }
    }

    transition!{
        dec_searching(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::DecSearching;
            assert(pre.waiting.searching >= 1) by {
                waits_ge(pre.hands, k, pre.n);
            };
            update waiting = Waiting { searching: (pre.waiting.searching - 1) as nat, ..pre.waiting };
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    transition!{
        enlist(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Enlist;
            update set = if pre.set.contains(k) { pre.set } else { pre.set.push(k) };
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    /// `present`は、`k`がまだ眠りの集合にいたかである。
    transition!{
        delist(k: nat, other: bool) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Delist;
            let present = pre.set.contains(k);
            update set = unlist(pre.set, k);
            add hands += [k => norm(idle::step_spec(
                h->Idle_pc,
                idle::Seen { other: other, present: present, ..unread() },
            ))];
        }
    }

    /// 眠りの集合の末尾のworkerを取り出し、`Wake`でそれを起こす。
    transition!{
        pass_on(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::PassOn;
            let popped = pre.set.len() > 0;
            update set = if popped { pre.set.drop_last() } else { pre.set };
            add hands += [k => put(
                idle::step_spec(h->Idle_pc, idle::Seen { popped: popped, ..unread() }),
                if popped { ISub::Carry { t: pre.set.last() } } else { ISub::None },
            )];
        }
    }

    transition!{
        carry_wake_sleeping(k: nat, t: nat) {
            remove slots -= [t => let s];
            require s.sleeping;
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Wake && h->Idle_sub == (ISub::Carry { t });
            update running = pre.running + 1;
            add slots += [t => SlotG { sleeping: false, woken: true, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
            update calm = pre.calm && t == 0;
        }
    }

    transition!{
        carry_wake_awake(k: nat, t: nat) {
            remove slots -= [t => let s];
            require !s.sleeping;
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Wake && h->Idle_sub == (ISub::Carry { t });
            add slots += [t => SlotG { woken: true, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    /// 走査の訪問が欄`j`の仕事を取る。走査は巡る順に欄を訪れ、仕事を取った訪問が走査を終える。
    transition!{
        scan_take(k: nat, j: nat) {
            remove listed -= [j => let l];
            remove slots -= [j => let s];
            require s.open > 0;
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Scan;
            require h->Idle_sub is None || h->Idle_sub is Scan;
            require visits(pre.n, k, scan_start(h, j), scan_done(h), j);
            add listed += [j => (s.open - 1) as nat];
            add slots += [j => SlotG { open: (s.open - 1) as nat, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, idle::Seen { took: true, ..unread() }))];
        }
    }

    /// 走査の訪問が欄`j`のdeckの最も古い段`top`のforkを取る: 語への1回のcompare-and-swap。`k`は何も持たず、その
    /// 仕事を持つworkerになる。段は片付くまで欄の`spare`にある。
    transition!{
        scan_take_join(k: nat, j: nat) {
            remove slots -= [j => let s];
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Scan;
            require h->Idle_sub is None || h->Idle_sub is Scan;
            require visits(pre.n, k, scan_start(h, j), scan_done(h), j);
            remove held -= [k => Option::<(nat, nat)>::None];
            remove deck -= [j => let d];
            require d.top < d.bottom;
            add deck += [j => DeckG { top: d.top + 1, ..d }];
            add slots += [j => SlotG {
                spare: s.spare.insert(d.top),
                lent: s.lent.insert(d.top, k),
                ..s
            }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, idle::Seen { took: true, ..unread() }))];
            add held += [k => Option::Some((j, d.top))];
            update stamp = pre.stamp.insert(k, pre.tick);
            update tick = pre.tick + 1;
        }
    }

    /// 走査の訪問が、欄`j`の一覧とdeckを空と読む。
    transition!{
        scan_miss(k: nat, j: nat) {
            have slots >= [j => let s];
            require s.open == 0;
            have deck >= [j => let d];
            require d.top >= d.bottom;
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Scan;
            require h->Idle_sub is None || h->Idle_sub is Scan;
            require visits(pre.n, k, scan_start(h, j), scan_done(h), j);
            add hands += [k => Pos::Idle {
                pc: h->Idle_pc,
                e: idle::Effect::Scan,
                sub: ISub::Scan { start: scan_start(h, j), done: scan_done(h) + 1 },
            }];
        }
    }

    /// ループの`Foreign`: `Roam`のworker `k`が、ほかの欄`j`のセルの仕事を取り、項を動かす`Work`に戻る。
    transition!{
        foreign(k: nat, j: nat) {
            require k != j;
            remove listed -= [j => let l];
            remove slots -= [j => let s];
            require s.open > 0;
            remove hands -= [k => Pos::Roam];
            add listed += [j => (s.open - 1) as nat];
            add slots += [j => SlotG { open: (s.open - 1) as nat, ..s }];
            add hands += [k => Pos::Work];
        }
    }

    /// ループの`Foreign`が欄`j`のdeckの最も古い段のforkを取る。`k`はその仕事を持つworkerになる。
    transition!{
        foreign_join(k: nat, j: nat) {
            require k != j;
            remove slots -= [j => let s];
            remove hands -= [k => Pos::Roam];
            remove held -= [k => Option::<(nat, nat)>::None];
            remove deck -= [j => let d];
            require d.top < d.bottom;
            add deck += [j => DeckG { top: d.top + 1, ..d }];
            add slots += [j => SlotG {
                spare: s.spare.insert(d.top),
                lent: s.lent.insert(d.top, k),
                ..s
            }];
            add hands += [k => Pos::Work];
            add held += [k => Option::Some((j, d.top))];
            update stamp = pre.stamp.insert(k, pre.tick);
            update tick = pre.tick + 1;
        }
    }

    /// ループがほかの一覧から取るか空きの手順に入る前: 項と項の間で、何も出しておらず、何も持たない。
    transition!{
        roam(k: nat) {
            have slots >= [k => let s];
            require s.lent.len() == 0;
            have fork >= [k => let f];
            require f.depth == 0 && !f.owing;
            remove hands -= [k => Pos::Work];
            have held >= [k => Option::<(nat, nat)>::None];
            add hands += [k => Pos::Roam];
        }
    }

    /// `Foreign`が何も取らずに`Work`に戻る。
    transition!{
        unroam(k: nat) {
            remove hands -= [k => Pos::Roam];
            add hands += [k => Pos::Work];
        }
    }

    transition!{
        scan_end(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Scan;
            require h->Idle_sub is None || h->Idle_sub is Scan;
            let done = if h->Idle_sub is Scan { h->Idle_sub->Scan_done } else { 0 };
            require done + 1 == pre.n;
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    // ---- `Park`: 自分の欄の区間で、runの語への操作を3つまで、それぞれ1つの遷移で行う ----

    transition!{
        park_refuse(k: nat) {
            remove slots -= [k => let s];
            remove hands -= [k => let h];
            require (h is Work && k != 0 && k == pre.mw) || (h is Idle && h->Idle_e == idle::Effect::Park
                && !mid(h));
            let pc = if h is Work { entry(k, pre.virt, idle::At::MainPark).0 } else { h->Idle_pc };
            add slots += [k => SlotG { woken: false, ..s }];
            add hands += [k => norm(idle::step_spec(pc, idle::Seen { quiet: false, ..unread() }))];
        }
    }

    transition!{
        park_begin(k: nat) {
            require k != 0;
            remove slots -= [k => let s];
            require !s.woken && s.inbox == 0 && !s.joining && !s.ended && (k == pre.mw || s.open == 0);
            remove hands -= [k => let h];
            require (h is Work && k == pre.mw) || (h is Idle && h->Idle_e == idle::Effect::Park
                && !mid(h));
            have held >= [k => Option::<(nat, nat)>::None];
            have fork >= [k => let f];
            require f.depth == 0 && !f.owing;
            let pc = if h is Work { entry(k, pre.virt, idle::At::MainPark).0 } else { h->Idle_pc };
            assert(!s.sleeping);
            update owed = pre.owed + 1;
            add slots += [k => SlotG { sleeping: true, ..s }];
            add hands += [k => Pos::Idle { pc, e: idle::Effect::Park, sub: ISub::Mid1 }];
        }
    }

    transition!{
        park_dec(k: nat) {
            remove hands -= [k => let h];
            require mid1(h);
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add hands += [k => if pre.running == 1 {
                norm(idle::step_spec(h->Idle_pc, idle::Seen { quiet: true, zero: true, ..unread() }))
            } else {
                Pos::Idle { pc: h->Idle_pc, e: idle::Effect::Park, sub: ISub::Mid2 }
            }];
        }
    }

    transition!{
        park_undo(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_sub is Mid2;
            assert(pre.owed >= 1) by {
                owe_sum_ge(pre.hands, k, pre.n);
            };
            update owed = (pre.owed - 1) as nat;
            add hands += [k => norm(idle::step_spec(
                h->Idle_pc,
                idle::Seen { quiet: true, zero: false, ..unread() },
            ))];
        }
    }

    /// worker 0の`Park`。worker 0は`owed`を使わず、その眠りは`Parked`からだけ判定に入る。
    transition!{
        park_zero() {
            remove slots -= [0 => let s];
            require !s.woken && s.inbox == 0 && !s.joining && !s.ended && s.open == 0;
            remove hands -= [0 => let h];
            require h is Idle && h->Idle_e == idle::Effect::Park && !mid(h);
            require h->Idle_pc.at is Parked;
            have held >= [0 => Option::<(nat, nat)>::None];
            have fork >= [0 => let f];
            require f.depth == 0 && !f.owing;
            assert(!s.sleeping);
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, 0, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add slots += [0 => SlotG { sleeping: true, ..s }];
            add hands += [0 => norm(idle::step_spec(
                h->Idle_pc,
                idle::Seen { quiet: true, zero: pre.running == 1, ..unread() },
            ))];
        }
    }

    /// `WakeZero`は、worker 0の欄の区間で`wake(0)`の後に`owed`を下げる。
    transition!{
        wake_zero_lower(k: nat) {
            have slots >= [0 => let s];
            require s.woken;
            remove hands -= [k => let h];
            require owes(h);
            assert(pre.owed >= 1) by {
                owe_sum_ge(pre.hands, k, pre.n);
            };
            update owed = (pre.owed - 1) as nat;
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    // ---- 眠りの出口 ----

    transition!{
        sleep_exit(k: nat) {
            require k != 0;
            remove slots -= [k => let s];
            require !s.sleeping;
            remove hands -= [k => let h];
            require slept(h);
            add slots += [k => SlotG { woken: false, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    /// 本物の時計で、worker 0のほかのworkerのdriverの待ちが自分で戻った。
    transition!{
        self_wake(k: nat) {
            require k != 0 && !pre.virt;
            remove slots -= [k => let s];
            require s.sleeping;
            remove hands -= [k => let h];
            require slept(h);
            update running = pre.running + 1;
            add slots += [k => SlotG { sleeping: false, woken: false, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
            update calm = false;
        }
    }

    /// 判定の`WaitUntil`か`Advance`のdriverの待ちの後。位置は変わらない。
    transition!{
        zero_woke_sleeping() {
            remove slots -= [0 => let s];
            require s.sleeping;
            have hands >= [0 => let h];
            require h is Verdict && (h->Verdict_e == verdict::Effect::WaitUntil || h->Verdict_e
                == verdict::Effect::Advance);
            update running = pre.running + 1;
            add slots += [0 => SlotG { sleeping: false, woken: false, ..s }];
        }
    }

    transition!{
        zero_woke_awake() {
            remove slots -= [0 => let s];
            require !s.sleeping;
            have hands >= [0 => let h];
            require h is Verdict && (h->Verdict_e == verdict::Effect::WaitUntil || h->Verdict_e
                == verdict::Effect::Advance);
            add slots += [0 => SlotG { woken: false, ..s }];
        }
    }

    /// メインのworkerが自分で眠りを終える (`rise`で何かがある)。誰もそれを起こしていない。
    transition!{
        rise_self(k: nat) {
            require k != 0 && k == pre.mw;
            remove slots -= [k => let s];
            require s.sleeping;
            remove hands -= [k => let h];
            require slept(h);
            update running = pre.running + 1;
            add slots += [k => SlotG { sleeping: false, woken: false, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
            update calm = false;
        }
    }

    /// 時計の門: 眠りを終えたworkerは、worker 0が時計を持たない間だけ進む。
    transition!{
        pass(k: nat) {
            require k != 0;
            have slots >= [0 => let s0];
            require !s0.advancing;
            remove hands -= [k => let h];
            require risen(h);
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    // ---- worker 0の判定 ----

    transition!{
        count() {
            remove hands -= [0 => let h];
            require (slept(h) && h->Idle_pc.at is Slept) || (h is Verdict && h->Verdict_e
                == verdict::Effect::Count && h->Verdict_sub is None);
            let pc = if h is Verdict { h->Verdict_pc } else { start(pre.virt).0 };
            add hands += [0 => judged(verdict::step_spec(
                pc,
                verdict::Seen { others_running: pre.running != 0, ..verdict::unread() },
            ))];
            update calm = pre.running == 0;
        }
    }

    /// `Lists`の1回の読み: 欄`j`の`listed`を読む。欄は0から順に読み、0でないものを読んだら読むのをやめる。
    transition!{
        lists_visit(j: nat) {
            have listed >= [j => let l];
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_e == verdict::Effect::Lists;
            require h->Verdict_sub is None || h->Verdict_sub is Lists;
            require lists_next(h->Verdict_sub) == j && !lists_any(h->Verdict_sub);
            add hands += [0 => Pos::Verdict {
                pc: h->Verdict_pc,
                e: h->Verdict_e,
                sub: VSub::Lists { next: j + 1, any: l > 0 },
            }];
        }
    }

    /// `Lists`の終わり: 0でない`listed`を読んだか、すべての欄を読んだ。
    transition!{
        lists_end() {
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_e == verdict::Effect::Lists;
            require h->Verdict_sub is None || h->Verdict_sub is Lists;
            require lists_any(h->Verdict_sub) || lists_next(h->Verdict_sub) == pre.n;
            add hands += [0 => judged(verdict::step_spec(
                h->Verdict_pc,
                verdict::Seen { listed: lists_any(h->Verdict_sub), ..verdict::unread() },
            ))];
        }
    }

    transition!{
        registry(r: verdict::Registered) {
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_e == verdict::Effect::Registry && h->Verdict_sub is None;
            add hands += [0 => judged(verdict::step_spec(
                h->Verdict_pc,
                verdict::Seen {
                    timer: r.timer,
                    ops: r.ops,
                    signal_waiters: r.signal_waiters,
                    root: r.root,
                    ..verdict::unread()
                },
            ))];
        }
    }

    /// 判定の条件変数の待ち (`Wait`と、driverのない`WaitUntil`) の出口。
    transition!{
        rest() {
            have slots >= [0 => let s];
            require !s.sleeping;
            remove hands -= [0 => let h];
            require h is Verdict && (h->Verdict_e == verdict::Effect::Wait || h->Verdict_e
                == verdict::Effect::WaitUntil) && h->Verdict_sub is None;
            add hands += [0 => judged(verdict::step_spec(h->Verdict_pc, verdict::unread()))];
        }
    }

    transition!{
        after_wait(stalled: bool) {
            remove hands -= [0 => let h];
            require h is Verdict && (h->Verdict_e == verdict::Effect::WaitUntil || h->Verdict_e
                == verdict::Effect::Advance) && h->Verdict_sub is None;
            add hands += [0 => judged(verdict::step_spec(
                h->Verdict_pc,
                verdict::Seen { stalled: stalled, ..verdict::unread() },
            ))];
        }
    }

    // `Own`の1つ目の呼び出し: `running`、`owed`をこの順に読み、最後に欄を読む

    transition!{
        own_running() {
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_e == verdict::Effect::Own && h->Verdict_sub is None;
            add hands += [0 => Pos::Verdict {
                pc: h->Verdict_pc,
                e: verdict::Effect::Own,
                sub: VSub::OwnA { zero: pre.running == 0 },
            }];
            update calm1 = pre.calm;
            update owing1 = pre.owing();
            update slots1 = pre.slots;
            update hands1 = pre.hands;
            update deck1 = pre.deck;
        }
    }

    transition!{
        own_owed() {
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is OwnA;
            add hands += [0 => Pos::Verdict {
                pc: h->Verdict_pc,
                e: h->Verdict_e,
                sub: VSub::OwnB { zero: h->Verdict_sub->OwnA_zero, owed0: pre.owed == 0 },
            }];
        }
    }

    transition!{
        own_holds() {
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is OwnB;
            add hands += [0 => Pos::Verdict {
                pc: h->Verdict_pc,
                e: h->Verdict_e,
                sub: VSub::OwnC {
                    zero: h->Verdict_sub->OwnB_zero,
                    owed0: h->Verdict_sub->OwnB_owed0,
                    holds: pre.holds,
                },
            }];
        }
    }

    transition!{
        own_slot() {
            have slots >= [0 => let s];
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is OwnC;
            add hands += [0 => Pos::Verdict {
                pc: h->Verdict_pc,
                e: h->Verdict_e,
                sub: VSub::Owned {
                    inbox: s.inbox > 0,
                    woken: s.woken,
                    running: !h->Verdict_sub->OwnC_zero,
                    owed: !h->Verdict_sub->OwnC_owed0,
                    holds: h->Verdict_sub->OwnC_holds,
                },
            }];
            update inbox0 = s.inbox > 0;
        }
    }

    transition!{
        own_facts(mail: bool, notice: bool, stop: bool) {
            have slots >= [0 => let s];
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is Owned;
            let o = h->Verdict_sub;
            add hands += [0 => judged(verdict::step_spec(
                h->Verdict_pc,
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
                },
            ))];
        }
    }

    /// worker 0が時計を持つ: 自分の欄の区間で`running == 0`を読む。
    transition!{
        hold() {
            require pre.virt;
            require pre.running == 0;
            remove slots -= [0 => let s];
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_e == verdict::Effect::Advance && h->Verdict_sub is None;
            add slots += [0 => SlotG { advancing: true, ..s }];
            add hands += [0 => Pos::Verdict { pc: h->Verdict_pc, e: h->Verdict_e, sub: VSub::Holding }];
        }
    }

    transition!{
        free() {
            remove slots -= [0 => let s];
            remove hands -= [0 => let h];
            require holding(h);
            add slots += [0 => SlotG { advancing: false, ..s }];
            add hands += [0 => Pos::Verdict { pc: h->Verdict_pc, e: h->Verdict_e, sub: VSub::None }];
        }
    }

    /// 判定を終える効果のどれでも: worker 0は眠った形を終え、空きの手順の`Delist`に戻る。
    transition!{
        end_sleeping() {
            remove slots -= [0 => let s];
            require s.sleeping;
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is None && terminal(h->Verdict_e);
            update running = pre.running + 1;
            add slots += [0 => SlotG { sleeping: false, woken: false, ..s }];
            add hands += [0 => norm(idle::step_spec(
                idle::Pc { at: idle::At::Slept, worker_0: true, virtual_clock: pre.virt },
                unread(),
            ))];
        }
    }

    transition!{
        end_awake() {
            remove slots -= [0 => let s];
            require !s.sleeping;
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is None && terminal(h->Verdict_e);
            add slots += [0 => SlotG { woken: false, ..s }];
            add hands += [0 => norm(idle::step_spec(
                idle::Pc { at: idle::At::Slept, worker_0: true, virtual_clock: pre.virt },
                unread(),
            ))];
        }
    }

    // ---- `holds`: 上げるのは`raise_holds`、下ろすのは`lower_holds`で、その後に同じ区間で`wake(0)`が続く ----

    transition!{
        raise_holds() {
            update holds = true;
        }
    }

    transition!{
        lower_holds() {
            update holds = false;
        }
    }

    // ---- workerの終わり: ループを出るworkerはすべての欄を順に終え、すべての欄が終わったと読んでから去る ----

    transition!{
        ended_sleeping(t: nat) {
            remove slots -= [t => let s];
            require s.sleeping;
            update running = pre.running + 1;
            add slots += [t => SlotG { sleeping: false, woken: true, joining: false, ended: true, ..s }];
            update calm = pre.calm && t == 0;
        }
    }

    transition!{
        ended_awake(t: nat) {
            remove slots -= [t => let s];
            require !s.sleeping;
            add slots += [t => SlotG { woken: true, joining: false, ended: true, ..s }];
        }
    }

    transition!{
        sweep(t: nat) {
            have slots >= [t => let s];
            require s.ended;
            update swept = if t == pre.swept { t + 1 } else { pre.swept };
        }
    }

    transition!{
        swept_seen(k: nat) {
            require pre.swept == pre.n;
            remove hands -= [k => let h];
            require h is Work;
            add hands += [k => Pos::Leaving];
        }
    }

    transition!{
        leave(k: nat) {
            remove slots -= [k => let s];
            remove hands -= [k => let h];
            require h is Leaving;
            assert(!s.sleeping && !s.joining && s.ended) by {
                ends_has(pre.slots, pre.hands, pre.swept, pre.n, pre.n, k);
            };
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add slots += [k => SlotG { left: true, ..s }];
            add hands += [k => Pos::Left];
            update gone = true;
        }
    }

    // ---- 実行のコードが要るもの: 数は溢れない ----

    property!{
        running_room(t: nat) {
            have slots >= [t => let s];
            require s.sleeping;
            assert(pre.running + 1 <= 2 * pre.n) by {
                run_sum_ge(pre.slots, pre.hands, t, pre.n);
            };
        }
    }

    /// 欄`t`の段`lv`の仕事を持つworkerは、その`lent`に載っていて、`t`は眠った形にない。
    property!{
        lent_has(h: nat, t: nat, lv: nat) {
            have slots >= [t => let s];
            have held >= [h => Option::Some((t, lv))];
            assert(s.lent.dom().contains(lv));
            assert(!s.sleeping) by {
                assert(deck_agrees(pre.deck[t], pre.fork[t]));
                assert(levels(s.spare, s.lent, s.joined, pre.deck[t].top));
            };
        }
    }

    /// deckの語とkitは合い、載った段のセルはkitのその段のセルである。語の操作がkitとともに使う。
    property!{
        deck_kit(k: nat) {
            have deck >= [k => let d];
            have fork >= [k => let f];
            assert(deck_agrees(d, f) && forall|i: nat| d.top <= i < d.bottom ==> #[trigger] d.ids[i]
                == f.cells[i as int]);
        }
    }

    /// kitのセルと欄のセルは同じである。段を足す区間が使う。
    property!{
        kit_cells(k: nat) {
            have slots >= [k => let s];
            have fork >= [k => let f];
            assert(f.cells == s.cells) by {
                assert(deck_cells(pre.deck[k], pre.fork[k], pre.slots[k].cells));
            };
        }
    }

    /// 載った最も古い段`top`は盗まれておらず、そのセルは欄のその段のセルである。盗む側が比較と交換で使う。
    property!{
        fresh_level(j: nat) {
            have slots >= [j => let s];
            have deck >= [j => let d];
            require d.top < d.bottom;
            assert(!s.spare.contains(d.top) && d.top < s.cells.len() && d.ids[d.top] == s.cells[d.top as
                int]) by {
                assert(deck_agrees(pre.deck[j], pre.fork[j]));
                assert(deck_cells(pre.deck[j], pre.fork[j], pre.slots[j].cells));
                assert(levels(s.spare, s.lent, s.joined, d.top));
            };
        }
    }

    /// 負っている段は盗まれた段で、そのセルは欄にある。`Joined`がまだ届いていなければ、その段は`lent`の鍵である。
    property!{
        owed_level(k: nat) {
            have slots >= [k => let s];
            have fork >= [k => let f];
            require f.owing;
            assert(s.spare.contains(f.depth) && f.cells == s.cells && f.depth < f.cells.len() && (
                !s.joined.contains(Some(f.depth)) ==> s.lent.dom().contains(f.depth))) by {
                assert(deck_agrees(pre.deck[k], pre.fork[k]));
                assert(deck_cells(pre.deck[k], pre.fork[k], pre.slots[k].cells));
                assert(levels(s.spare, s.lent, s.joined, pre.deck[k].top));
            };
        }
    }

    /// forkを持たず何も負わないworkerの仕事を、ほかのworkerは持たない。
    property!{
        no_loan(k: nat) {
            have slots >= [k => let s];
            have fork >= [k => let f];
            require f.depth == 0 && !f.owing;
            assert(s.lent.len() == 0) by {
                assert(deck_agrees(pre.deck[k], pre.fork[k]));
                assert(levels(s.spare, s.lent, s.joined, pre.deck[k].top));
                assert(s.lent.dom() =~= Set::<nat>::empty());
            };
        }
    }

    property!{
        waiting_room() {
            assert(pre.waiting.sleepers <= pre.n && pre.waiting.searching <= pre.n) by {
                waits_le(pre.hands, pre.n);
            };
        }
    }

    property!{
        owed_room(k: nat) {
            have hands >= [k => let h];
            require owe1(h) == 0;
            assert(pre.owed + 1 <= pre.n) by {
                owe_sum_ge(pre.hands, k, pre.n);
            };
        }
    }

    #[inductive(initialize)]
    fn initialize_inductive(post: Self, n: nat, mw: nat, virt: bool) {
        fill_is(n, fresh_slot());
        fill_is(n, 0nat);
        fill_is(n, Pos::Work);
        fill_is(n, Option::<(nat, nat)>::None);
        fill_is(n, fresh_deck());
        fill_is(n, fresh_fork());
        fresh_sums(post.slots, post.hands, n);
        crate::sleepers::distinct_empty();
        fresh_ends(post.slots, post.hands, n, n);
    }

    #[inductive(wake_sleeping)]
    fn wake_sleeping_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, t, pre.n);
    }

    #[inductive(wake_awake)]
    fn wake_awake_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, t, pre.n);
    }

    #[inductive(send_sleeping)]
    fn send_sleeping_inductive(pre: Self, post: Self, t: nat) {
        levels_none(pre.slots[t].spare, pre.slots[t].lent, pre.slots[t].joined, pre.deck[t].top);
        pushed_keeps(pre.slots[t].joined, None, Some(pre.slots[t].want));
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, t, pre.n);
    }

    #[inductive(send_awake)]
    fn send_awake_inductive(pre: Self, post: Self, t: nat) {
        levels_none(pre.slots[t].spare, pre.slots[t].lent, pre.slots[t].joined, pre.deck[t].top);
        pushed_keeps(pre.slots[t].joined, None, Some(pre.slots[t].want));
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, t, pre.n);
    }

    #[inductive(send_joined)]
    fn send_joined_inductive(pre: Self, post: Self, h: nat, t: nat, lv: nat) {
        assert(pre.slots[t].lent.dom().contains(lv));
        levels_sent(pre.slots[t].spare, pre.slots[t].lent, pre.slots[t].joined, pre.deck[t].top, lv);
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, t, pre.n);
        assert(post.held =~= pre.held.insert(h, None));
        joined_kept(pre, post, h, t, lv);
    }

    #[inductive(drain)]
    fn drain_inductive(pre: Self, post: Self, k: nat) {
        assert(deck_agrees(pre.deck[k], pre.fork[k]));
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(join_begin)]
    fn join_begin_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(join_stop)]
    fn join_stop_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(join_take)]
    fn join_take_inductive(pre: Self, post: Self, k: nat, at: nat) {
        assert(deck_agrees(pre.deck[k], pre.fork[k]));
        levels_taken(
            pre.slots[k].spare,
            pre.slots[k].lent,
            pre.slots[k].joined,
            pre.deck[k].top,
            at as int,
        );
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(push)]
    fn push_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(idle::Pc { at: idle::At::Publish, worker_0: k == 0, virtual_clock: pre.virt }, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(offer)]
    fn offer_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(idle::Pc { at: idle::At::Publish, worker_0: k == 0, virtual_clock: pre.virt }, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(pop)]
    fn pop_inductive(pre: Self, post: Self, k: nat) {
    }

    #[inductive(grow)]
    fn grow_inductive(pre: Self, post: Self, k: nat, c: CellId) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(probe)]
    fn probe_inductive(pre: Self, post: Self, k: nat) {
        let seen = pre.waiting.sleepers >= 1 && pre.waiting.searching == 0;
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { probe: seen, ..unread() });
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
        if !seen && !taker(pre.mw, k) {
            // 眠った取る側がいないか、探す取る側がいる
            if pre.waiting.sleepers == 0 {
                waits_ge(pre.hands, 0, pre.n);
                assert(rescuer(pre.mw, pre.n, post.hands, post.slots, 0, k));
            } else {
                let w = some_searcher(pre.hands, pre.n);
                assert(rescuer(pre.mw, pre.n, post.hands, post.slots, w, k));
            }
        }
    }

    #[inductive(take)]
    fn take_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(inc_sleepers)]
    fn inc_sleepers_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        let h = pre.hands[k];
        let pc = if h is Roam { entry(k, pre.virt, idle::At::Idle).0 } else { h->Idle_pc };
        ipair_step(idle::Pc { at: idle::At::Idle, worker_0: k == 0, virtual_clock: pre.virt }, unread());
        ipair_step(pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(dec_sleepers)]
    fn dec_sleepers_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(inc_searching)]
    fn inc_searching_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        let h = pre.hands[k];
        let pc = if h is Roam { entry(k, pre.virt, idle::At::Search).0 } else { h->Idle_pc };
        ipair_step(pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(dec_searching)]
    fn dec_searching_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(enlist)]
    fn enlist_inductive(pre: Self, post: Self, k: nat) {
        set_keeps(pre.set, k);
        if !pre.set.contains(k) {
            crate::sleepers::distinct_push(pre.set, k);
        }
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(delist)]
    fn delist_inductive(pre: Self, post: Self, k: nat, other: bool) {
        set_keeps(pre.set, k);
        crate::sleepers::distinct_unlist(pre.set, k);
        let present = pre.set.contains(k);
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { other: other, present: present, ..unread() });
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(pass_on)]
    fn pass_on_inductive(pre: Self, post: Self, k: nat) {
        let popped = pre.set.len() > 0;
        set_keeps(pre.set, k);
        if popped {
            crate::sleepers::distinct_drop_last(pre.set);
        }
        if popped {
            assert(carries(post.hands[k], pre.set.last()));
        }
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { popped: popped, ..unread() });
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
        if popped {
            assert(pre.set.last() == pre.set[pre.set.len() - 1]);
        }
        if !popped && !taker(pre.mw, k) {
            // 集合は空なので、worker 0が起こされずに眠るなら、`popped`がそれを起こす相手として持つworkerを与える
            if doomed_for(pre.n, 0, k, pre.hands[0], pre.slots[0]) {
                assert(!pre.set.contains(0));
                let p = choose|p: nat| p < pre.n && #[trigger] carries(pre.hands[p], 0);
                assert(rescuer(pre.mw, pre.n, post.hands, post.slots, p, k));
            } else {
                assert(rescuer(pre.mw, pre.n, post.hands, post.slots, 0, k));
            }
        }
    }

    #[inductive(carry_wake_sleeping)]
    fn carry_wake_sleeping_inductive(pre: Self, post: Self, k: nat, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, t, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, pre.hands, t, pre.n, pre.swept, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
        if !taker(pre.mw, k) {
            assert(rescuer(pre.mw, pre.n, post.hands, post.slots, t, k));
        }
    }

    #[inductive(carry_wake_awake)]
    fn carry_wake_awake_inductive(pre: Self, post: Self, k: nat, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, t, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, pre.hands, t, pre.n, pre.swept, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
        if !taker(pre.mw, k) {
            assert(rescuer(pre.mw, pre.n, post.hands, post.slots, t, k));
        }
    }

    #[inductive(scan_take)]
    fn scan_take_inductive(pre: Self, post: Self, k: nat, j: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, j, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, pre.hands, j, pre.n, pre.swept, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { took: true, ..unread() });
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(scan_take_join)]
    fn scan_take_join_inductive(pre: Self, post: Self, k: nat, j: nat) {
        let lv = pre.deck[j].top;
        levels_stolen(pre.slots[j].spare, pre.slots[j].lent, pre.slots[j].joined, lv, k);
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, j, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, pre.hands, j, pre.n, pre.swept, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { took: true, ..unread() });
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
        assert(post.held =~= pre.held.insert(k, Some((j, lv))));
        lend_kept(pre, post, k, j, lv);
    }

    #[inductive(scan_miss)]
    fn scan_miss_inductive(pre: Self, post: Self, k: nat, j: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        // 今訪れた欄`j`のほかの欄について、走査がそれを見たかは変わらない
        let st = scan_start(pre.hands[k], j);
        let d = scan_done(pre.hands[k]);
        orders(pre.n, k, st);
        assert(order(pre.n, k, st, j) == d);
        assert forall|i: nat|
            i < pre.n && i != j && #[trigger] rescuer(pre.mw, pre.n, pre.hands, pre.slots, k, i)
            implies rescuer(pre.mw, pre.n, post.hands, post.slots, k, i) by {
            assert(order(pre.n, k, st, i) != d);
        }
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, j);
    }

    #[inductive(foreign)]
    fn foreign_inductive(pre: Self, post: Self, k: nat, j: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, j, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, pre.hands, j, pre.n, pre.swept, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(foreign_join)]
    fn foreign_join_inductive(pre: Self, post: Self, k: nat, j: nat) {
        let lv = pre.deck[j].top;
        levels_stolen(pre.slots[j].spare, pre.slots[j].lent, pre.slots[j].joined, lv, k);
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, j, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, pre.hands, j, pre.n, pre.swept, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
        assert(post.held =~= pre.held.insert(k, Some((j, lv))));
        lend_kept(pre, post, k, j, lv);
    }

    #[inductive(roam)]
    fn roam_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(unroam)]
    fn unroam_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(scan_end)]
    fn scan_end_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        // 眠りの走査はほかの欄をみな空と見たので、`Park`に進んでもどの欄についても眠る形のままである
        if pre.hands[k]->Idle_sub is Scan {
            let st = pre.hands[k]->Idle_sub->Scan_start;
            orders(pre.n, k, st);
            assert forall|i: nat|
                i < pre.n && #[trigger] rescuer(pre.mw, pre.n, pre.hands, pre.slots, k, i)
                implies rescuer(pre.mw, pre.n, post.hands, post.slots, k, i) by {
                assert(order(pre.n, k, st, i) < pre.n - 1);
            }
        }
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(park_refuse)]
    fn park_refuse_inductive(pre: Self, post: Self, k: nat) {
        let h = pre.hands[k];
        let pc = if h is Work { entry(k, pre.virt, idle::At::MainPark).0 } else { h->Idle_pc };
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(idle::Pc { at: idle::At::MainPark, worker_0: k == 0, virtual_clock: pre.virt }, unread());
        ipair_step(pc, idle::Seen { quiet: false, ..unread() });
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(park_begin)]
    fn park_begin_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(idle::Pc { at: idle::At::MainPark, worker_0: k == 0, virtual_clock: pre.virt }, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(park_dec)]
    fn park_dec_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { quiet: true, zero: true, ..unread() });
        if pre.running == 1 {
            assert(owes(post.hands[k]));
        }
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(park_undo)]
    fn park_undo_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { quiet: true, zero: false, ..unread() });
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(park_zero)]
    fn park_zero_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        ipair_step(pre.hands[0]->Idle_pc, idle::Seen { quiet: true, zero: pre.running == 1, ..unread() });
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(wake_zero_lower)]
    fn wake_zero_lower_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(sleep_exit)]
    fn sleep_exit_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(self_wake)]
    fn self_wake_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(zero_woke_sleeping)]
    fn zero_woke_sleeping_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(zero_woke_awake)]
    fn zero_woke_awake_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(rise_self)]
    fn rise_self_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(pass)]
    fn pass_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(count)]
    fn count_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        hands_kept(pre, post, 0);
        let h = pre.hands[0];
        let pc = if h is Verdict { h->Verdict_pc } else { start(pre.virt).0 };
        vpair_step(verdict::Pc { at: verdict::At::Start, virtual_clock: pre.virt, stalled: false }, verdict::unread());
        vpair_step(pc, verdict::Seen { others_running: pre.running != 0, ..verdict::unread() });
        // `Count`の後の位置が決めた効果でなく、0を読んだなら`counted`であることを先に示す。多くの不変条件がこの2つを
        // 読み、示さなければ解く側がそれを不変条件ごとに導き直して、検証の費用が大きくなる
        verdict::only_owned_decides(
            pc,
            verdict::Seen { others_running: pre.running != 0, ..verdict::unread() },
        );
        assert(!decided(post.hands[0]));
        assert(pre.running == 0 ==> counted(post.hands[0]));
        // worker 0は前も後も`Roam`から入った位置にあり、forkを持たない。`rests`をworkerごとに導き直させない
        assert(roaming(pre.hands[0]) && roaming(post.hands[0]));
        assert(pre.fork[0].depth == 0 && !pre.fork[0].owing);
        if pre.running == 0 {
            assert forall|k: nat| 0 < k < post.n implies (#[trigger] post.slots[k]).sleeping
                || post.hands[k] is Left by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            }
            assert forall|k: nat| k < post.n implies !(#[trigger] post.hands[k] is Leaving) by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            }
        }
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(lists_visit)]
    fn lists_visit_inductive(pre: Self, post: Self, j: nat) {
        // `count_inductive`と同じく、位置の2つの事実を先に示して費用を抑える
        assert(counted(post.hands[0]) && !decided(post.hands[0]));
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(lists_end)]
    fn lists_end_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        let sub = pre.hands[0]->Verdict_sub;
        vpair_step(
            pre.hands[0]->Verdict_pc,
            verdict::Seen { listed: lists_any(sub), ..verdict::unread() },
        );
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(registry)]
    fn registry_inductive(pre: Self, post: Self, r: verdict::Registered) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        vpair_step(
            pre.hands[0]->Verdict_pc,
            verdict::Seen {
                timer: r.timer,
                ops: r.ops,
                signal_waiters: r.signal_waiters,
                root: r.root,
                ..verdict::unread()
            },
        );
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(rest)]
    fn rest_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        vpair_step(pre.hands[0]->Verdict_pc, verdict::unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(after_wait)]
    fn after_wait_inductive(pre: Self, post: Self, stalled: bool) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        vpair_step(pre.hands[0]->Verdict_pc, verdict::Seen { stalled: stalled, ..verdict::unread() });
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(own_running)]
    fn own_running_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        if pre.running == 0 && pre.calm && !pre.owing() {
            assert forall|k: nat| k < pre.n implies (#[trigger] pre.slots[k]).sleeping
                || pre.hands[k] is Left by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            }
            assert forall|k: nat| k < pre.n implies !owes(#[trigger] pre.hands[k]) && !carrying(
                pre.hands[k],
            ) by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
                assert(!owing_any(pre.hands, pre.n));
            }
            assert forall|k: nat| k < pre.n && !(pre.hands[k] is Left) implies (
            #[trigger] pre.slots[k]).inbox == 0 by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            }
            assert forall|k: nat| k < pre.n implies !(#[trigger] pre.slots[k]).joining by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            }
        }
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(own_owed)]
    fn own_owed_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        if pre.owing() {
            owing_counts(pre.hands, pre.n);
        }
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(own_holds)]
    fn own_holds_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(own_slot)]
    fn own_slot_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(own_facts)]
    fn own_facts_inductive(pre: Self, post: Self, mail: bool, notice: bool, stop: bool) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        let o = pre.hands[0]->Verdict_sub;
        vpair_step(
            pre.hands[0]->Verdict_pc,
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
            },
        );
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(hold)]
    fn hold_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        assert forall|k: nat| 0 < k < post.n implies resting(#[trigger] post.hands[k])
            || post.hands[k] is Left by {
            run_sum_ge(pre.slots, pre.hands, k, pre.n);
        }
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(free)]
    fn free_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(end_sleeping)]
    fn end_sleeping_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        ipair_step(idle::Pc { at: idle::At::Slept, worker_0: true, virtual_clock: pre.virt }, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(end_awake)]
    fn end_awake_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        carried_kept(pre.hands, post.hands, 0, pre.n);
        ipair_step(idle::Pc { at: idle::At::Slept, worker_0: true, virtual_clock: pre.virt }, unread());
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(raise_holds)]
    fn raise_holds_inductive(pre: Self, post: Self) {
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(lower_holds)]
    fn lower_holds_inductive(pre: Self, post: Self) {
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, 0, pre.n);
    }

    #[inductive(ended_sleeping)]
    fn ended_sleeping_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, t, pre.n);
    }

    #[inductive(ended_awake)]
    fn ended_awake_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n, pre.swept, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, t, pre.n);
    }

    #[inductive(sweep)]
    fn sweep_inductive(pre: Self, post: Self, t: nat) {
        if t == pre.swept {
            ends_more(pre.slots, pre.hands, pre.swept, pre.n, pre.n);
        }
    }

    #[inductive(swept_seen)]
    fn swept_seen_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        ends_has(pre.slots, pre.hands, pre.swept, pre.n, pre.n, 0);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }

    #[inductive(leave)]
    fn leave_inductive(pre: Self, post: Self, k: nat) {
        ends_has(pre.slots, pre.hands, pre.swept, pre.n, pre.n, k);
        ends_has(pre.slots, pre.hands, pre.swept, pre.n, pre.n, 0);
        if k != 0 {
            // worker 0の欄は終わっているので、worker 0は眠った形になく`running`に数えられ、`running`は1以上に残る
            run_sum_ge(post.slots, post.hands, 0, post.n);
        }
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        ends_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n, pre.swept, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        carried_kept(pre.hands, post.hands, k, pre.n);
        rescued_kept(pre.mw, pre.n, pre.hands, pre.slots, post.hands, post.slots, k, pre.n);
    }
}}

} // verus!
