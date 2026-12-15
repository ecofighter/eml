//! 空きの手順 (docs/implementation/architecture.mdの「`eml_steps`の内部」)。

#[allow(unused_imports)]
use vstd::prelude::*;

verus! {

/// シェルの1回のアトミックな操作か、1つのlockの区間。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Effect {
    /// 出す側の自分の欄の区間: 仕事を積んで`listed`を上げ、同じ呼び出しの中で`sleepers > 0 && searching == 0`を1回の
    /// 読みで読む。
    Push,
    /// 眠りの集合の区間: 載ったworkerを1つ取り出す。
    PassOn,
    /// 取り出したworkerの欄の区間: `woken`を立て、眠った形なら形を終えて`running`に数える。鳴らすのは区間の後である。
    Wake,
    IncSleepers,
    DecSleepers,
    IncSearching,
    DecSearching,
    Enlist,
    Delist,
    /// ほかの欄をそれぞれのlockの下で1回ずつ訪れ、仕事のある最初の一覧から最も古い仕事を取る。
    Scan,
    /// 自分の欄の区間: 受け箱、`woken`、止める語を読み直す。どれも静かなら眠った形になって`running`から抜け、
    /// それで`running`が0になったかを返す。worker 0以外のworkerは、`running`を減らす前にrunの`owed`を上げ、減らしても0に
    /// ならなかったときは同じ区間で下げ直す。`Own`は別のlockの下で`running`、次に`owed`を読むので、減らした後に上げると、
    /// `running`が0、`owed`が0で、worker 0がまだ起こされていない瞬間が残る。
    Park,
    /// `Wake`と同じようにworker 0を起こし、worker 0の欄の同じ区間で`owed`を下げる。
    WakeZero,
    /// 眠った形が終わるまで待つ。worker 0ではこれが判定である。
    Sleep,
    /// 時計の門。仮想の時計で、眠りを終えたworker 0のほかのworkerが、ほかの何よりも先に通る。worker 0の欄の区間で
    /// `advancing`を読み、立っている間はその欄の条件変数で待つ。
    Gate,
    /// 取った仕事があればそれを持って、ループに戻る。
    Work,
}

/// 手順のどこにいるか。各値はシェルが直前に行った効果を表し、始めの値`Publish`、`Idle`、`Search`、`MainPark`は入口を
/// 表す。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum At {
    Publish,
    Pushed,
    PassedOn,
    Woke,
    Idle,
    /// ほかのworkerから取った仕事を動かし終えたworkerの入口。眠る側でなく探す側として始まる。
    Search,
    /// `rescan`: 規則3の探索が何も取らず、workerは走査の前に自分を載せ直す。
    RaisedSleepers { rescan: bool },
    Enlisted { rescan: bool },
    LoweredSearching,
    Scanned,
    Parked,
    WokeZero,
    Slept,
    /// 仮想の時計で眠りを終え、まだ時計の門を通っていない。
    Risen,
    /// `took`: workerは走査で仕事を取った。`slept`: この`Delist`は眠りの後 (`Slept`か`Risen`から) に来た。拒まれた`Park`
    /// や仕事を取った走査の後では偽である。
    Delisted { took: bool, slept: bool },
    /// `search`: workerはほかの仕事なしに眠りを抜け、また眠る前に探索する。`Delist`が読んだ`other`から決まる。worker 0は
    /// 眠り (判定) の後には探索しない。`pass`: workerは起こしを渡す。仕事を取ったか、`PassOn`がworkerを眠りの集合から
    /// 取り出したからである。
    LoweredSleepers { search: bool, pass: bool },
    RaisedSearching,
    Searched,
    Found,
    MainPark,
    MainParked,
    MainWokeZero,
    MainSlept,
    MainRisen,
    Done,
}

/// `worker_0`: workerは判定を眠りとして流すので、worker 0を自分で起こすことはない。`virtual_clock`: runは仮想の時計で
/// 動き、worker 0のほかのworkerは眠りの後に時計の門を通る。runの間変わらない。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Pc {
    pub at: At,
    pub worker_0: bool,
    pub virtual_clock: bool,
}

/// シェルが直前の効果で読んだもの: `Push`で`probe`、`PassOn`で`popped`、`Scan`で`took`、`Park`で`quiet` (workerが眠っ
/// た形になった) と`zero` (`running`から抜けて0にした)、`Delist`で`present`。`other`はこれとは別で、シェルが`Delist`
/// より前に読んだ事実を`Delist`に渡す。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Seen {
    pub probe: bool,
    pub popped: bool,
    pub took: bool,
    pub quiet: bool,
    pub zero: bool,
    /// `other`は`Delist`が読む: ループにすることがある。これは片側の事実である。シェルは、`Park`か眠りの出口でカーネルが
    /// 答えたものと、その後の集めが見つけたものの論理和を渡す。シェルは、カーネルの次の手順の時点でworkerの準備のでき
    /// た列が空でないか、受け箱の事実が立つか、止めるビットが立っているか、待ちが自分で戻ったときはいつも真と答え、その
    /// どれももう成り立たないときにも真と答えてよい。シェルは知らせと止める語を区間の中で読み、区間の後にはこのworker
    /// だけが変えるもの、つまり続く集めが準備のできた列に残したものと、workerが負うmailを見る借りを読む。理由のない真の
    /// 答えはループの1周で、それはparkする前にまた集合に入って走査する。読んだ後に届いた知らせは起こしを伴うので、次の
    /// `Park`は静かでない。
    pub other: bool,
    /// `present`は`Delist`が読む: workerはまだ眠りの集合にいた。それなら`PassOn`はworkerを取り出しておらず、渡す起こしは
    /// ない。
    pub present: bool,
}

/// 何も読んでいない`Seen`。入口の手順は何も読まない。
pub open spec fn unread() -> Seen {
    Seen {
        probe: false,
        popped: false,
        took: false,
        quiet: false,
        zero: false,
        other: false,
        present: false,
    }
}

pub(crate) fn none() -> (r: Seen)
    ensures
        r == unread(),
{
    Seen {
        probe: false,
        popped: false,
        took: false,
        quiet: false,
        zero: false,
        other: false,
        present: false,
    }
}

impl Effect {
    /// `self == o`の実行できる形。導いた`PartialEq`には仕様がないので、カーネルはこれで比べる。
    pub fn same(self, o: Effect) -> (r: bool)
        ensures
            r == (self == o),
    {
        matches!(
            (self, o),
            (Effect::Push, Effect::Push)
            | (Effect::PassOn, Effect::PassOn)
            | (Effect::Wake, Effect::Wake)
            | (Effect::IncSleepers, Effect::IncSleepers)
            | (Effect::DecSleepers, Effect::DecSleepers)
            | (Effect::IncSearching, Effect::IncSearching)
            | (Effect::DecSearching, Effect::DecSearching)
            | (Effect::Enlist, Effect::Enlist)
            | (Effect::Delist, Effect::Delist)
            | (Effect::Scan, Effect::Scan)
            | (Effect::Park, Effect::Park)
            | (Effect::WakeZero, Effect::WakeZero)
            | (Effect::Sleep, Effect::Sleep)
            | (Effect::Gate, Effect::Gate)
            | (Effect::Work, Effect::Work)
        )
    }
}

pub open spec fn to(pc: Pc, at: At, e: Effect) -> (Pc, Effect) {
    (Pc { at, worker_0: pc.worker_0, virtual_clock: pc.virtual_clock }, e)
}

pub open spec fn step_spec(pc: Pc, seen: Seen) -> (Pc, Effect) {
    match pc.at {
        At::Publish => to(pc, At::Pushed, Effect::Push),
        At::Pushed => if seen.probe {
            to(pc, At::PassedOn, Effect::PassOn)
        } else {
            to(pc, At::Done, Effect::Work)
        },
        At::PassedOn => if seen.popped {
            to(pc, At::Woke, Effect::Wake)
        } else {
            to(pc, At::Done, Effect::Work)
        },
        At::Woke => to(pc, At::Done, Effect::Work),
        At::Idle => to(pc, At::RaisedSleepers { rescan: false }, Effect::IncSleepers),
        At::Search => to(pc, At::RaisedSearching, Effect::IncSearching),
        At::RaisedSleepers { rescan } => to(pc, At::Enlisted { rescan }, Effect::Enlist),
        At::Enlisted { rescan } => if rescan {
            to(pc, At::LoweredSearching, Effect::DecSearching)
        } else {
            to(pc, At::Scanned, Effect::Scan)
        },
        At::LoweredSearching => to(pc, At::Scanned, Effect::Scan),
        At::Scanned => if seen.took {
            to(pc, At::Delisted { took: true, slept: false }, Effect::Delist)
        } else {
            to(pc, At::Parked, Effect::Park)
        },
        At::Parked => if !seen.quiet {
            to(pc, At::Delisted { took: false, slept: false }, Effect::Delist)
        } else if seen.zero && !pc.worker_0 {
            to(pc, At::WokeZero, Effect::WakeZero)
        } else {
            to(pc, At::Slept, Effect::Sleep)
        },
        At::WokeZero => to(pc, At::Slept, Effect::Sleep),
        At::Slept => if pc.virtual_clock && !pc.worker_0 {
            to(pc, At::Risen, Effect::Gate)
        } else {
            to(pc, At::Delisted { took: false, slept: true }, Effect::Delist)
        },
        At::Risen => to(pc, At::Delisted { took: false, slept: true }, Effect::Delist),
        At::Delisted { took, slept } => to(
            pc,
            At::LoweredSleepers {
                search: !took && !seen.other && !(slept && pc.worker_0),
                pass: took || !seen.present,
            },
            Effect::DecSleepers,
        ),
        At::LoweredSleepers { search, pass } => if search {
            to(pc, At::RaisedSearching, Effect::IncSearching)
        } else if pass {
            to(pc, At::PassedOn, Effect::PassOn)
        } else {
            to(pc, At::Done, Effect::Work)
        },
        At::RaisedSearching => to(pc, At::Searched, Effect::Scan),
        At::Searched => if seen.took {
            to(pc, At::Found, Effect::DecSearching)
        } else {
            to(pc, At::RaisedSleepers { rescan: true }, Effect::IncSleepers)
        },
        At::Found => to(pc, At::PassedOn, Effect::PassOn),
        At::MainPark => to(pc, At::MainParked, Effect::Park),
        At::MainParked => if !seen.quiet {
            to(pc, At::Done, Effect::Work)
        } else if seen.zero {
            to(pc, At::MainWokeZero, Effect::WakeZero)
        } else {
            to(pc, At::MainSlept, Effect::Sleep)
        },
        At::MainWokeZero => to(pc, At::MainSlept, Effect::Sleep),
        At::MainSlept => if pc.virtual_clock {
            to(pc, At::MainRisen, Effect::Gate)
        } else {
            to(pc, At::Done, Effect::Work)
        },
        At::MainRisen => to(pc, At::Done, Effect::Work),
        At::Done => to(pc, At::Done, Effect::Work),
    }
}

/// 次の効果がこの位置に導くworkerは`IncSleepers`を行い、まだ`DecSleepers`を行っていない。`sleepers`はそのworkerを
/// 数える。
pub open spec fn sleeper_at(at: At) -> bool {
    match at {
        At::Enlisted { .. }
        | At::LoweredSearching
        | At::Scanned
        | At::Parked
        | At::WokeZero
        | At::Slept
        | At::Risen
        | At::Delisted { .. }
        | At::LoweredSleepers { .. } => true,
        _ => false,
    }
}

/// 次の効果がこの位置に導くworkerは`IncSearching`を行い、まだ`DecSearching`を行っていない。`searching`はそのworkerを
/// 数える。
pub open spec fn searcher_at(at: At) -> bool {
    match at {
        At::Searched | At::Found | At::LoweredSearching => true,
        At::RaisedSleepers { rescan } | At::Enlisted { rescan } => rescan,
        _ => false,
    }
}

/// workerが2つの数に入るか出るかは、それを上げ下げする効果を行ったときだけ変わる。`pc.at`は次の効果が導く位置で、
/// `step_spec`はその効果を行った後の次の位置を答える。
pub proof fn the_counts_move_only_at_their_effects(pc: Pc, seen: Seen)
    ensures
        sleeper_at(step_spec(pc, seen).0.at) == if pc.at is RaisedSleepers {
            true
        } else if pc.at is LoweredSleepers {
            false
        } else {
            sleeper_at(pc.at)
        },
        searcher_at(step_spec(pc, seen).0.at) == if pc.at is RaisedSearching {
            true
        } else if pc.at is LoweredSearching || pc.at is Found {
            false
        } else {
            searcher_at(pc.at)
        },
{
}

// `par`のforkの道 (docs/spec/scheduler.mdの「`par`のforkとjoin」) で呼び手に畳まれたままでなければならない。
// ただの`#[inline]`では外に置かれた
#[inline(always)]
pub fn step(pc: Pc, seen: Seen) -> (r: (Pc, Effect))
    ensures
        r == step_spec(pc, seen),
{
    let (at, e) = match pc.at {
        At::Publish => (At::Pushed, Effect::Push),
        At::Pushed => if seen.probe {
            (At::PassedOn, Effect::PassOn)
        } else {
            (At::Done, Effect::Work)
        },
        At::PassedOn => if seen.popped {
            (At::Woke, Effect::Wake)
        } else {
            (At::Done, Effect::Work)
        },
        At::Woke => (At::Done, Effect::Work),
        At::Idle => (At::RaisedSleepers { rescan: false }, Effect::IncSleepers),
        At::Search => (At::RaisedSearching, Effect::IncSearching),
        At::RaisedSleepers { rescan } => (At::Enlisted { rescan }, Effect::Enlist),
        At::Enlisted { rescan } => if rescan {
            (At::LoweredSearching, Effect::DecSearching)
        } else {
            (At::Scanned, Effect::Scan)
        },
        At::LoweredSearching => (At::Scanned, Effect::Scan),
        At::Scanned => if seen.took {
            (At::Delisted { took: true, slept: false }, Effect::Delist)
        } else {
            (At::Parked, Effect::Park)
        },
        At::Parked => if !seen.quiet {
            (At::Delisted { took: false, slept: false }, Effect::Delist)
        } else if seen.zero && !pc.worker_0 {
            (At::WokeZero, Effect::WakeZero)
        } else {
            (At::Slept, Effect::Sleep)
        },
        At::WokeZero => (At::Slept, Effect::Sleep),
        At::Slept => if pc.virtual_clock && !pc.worker_0 {
            (At::Risen, Effect::Gate)
        } else {
            (At::Delisted { took: false, slept: true }, Effect::Delist)
        },
        At::Risen => (At::Delisted { took: false, slept: true }, Effect::Delist),
        At::Delisted { took, slept } => (
            At::LoweredSleepers {
                search: !took && !seen.other && !(slept && pc.worker_0),
                pass: took || !seen.present,
            },
            Effect::DecSleepers,
        ),
        At::LoweredSleepers { search, pass } => if search {
            (At::RaisedSearching, Effect::IncSearching)
        } else if pass {
            (At::PassedOn, Effect::PassOn)
        } else {
            (At::Done, Effect::Work)
        },
        At::RaisedSearching => (At::Searched, Effect::Scan),
        At::Searched => if seen.took {
            (At::Found, Effect::DecSearching)
        } else {
            (At::RaisedSleepers { rescan: true }, Effect::IncSleepers)
        },
        At::Found => (At::PassedOn, Effect::PassOn),
        At::MainPark => (At::MainParked, Effect::Park),
        At::MainParked => if !seen.quiet {
            (At::Done, Effect::Work)
        } else if seen.zero {
            (At::MainWokeZero, Effect::WakeZero)
        } else {
            (At::MainSlept, Effect::Sleep)
        },
        At::MainWokeZero => (At::MainSlept, Effect::Sleep),
        At::MainSlept => if pc.virtual_clock {
            (At::MainRisen, Effect::Gate)
        } else {
            (At::Done, Effect::Work)
        },
        At::MainRisen => (At::Done, Effect::Work),
        At::Done => (At::Done, Effect::Work),
    };
    (Pc { at, worker_0: pc.worker_0, virtual_clock: pc.virtual_clock }, e)
}

/// 入口`entry`の最初の効果。入口の手順は何も読まないので、シェルはこれを`step`なしに求める。カーネルはその後の手順を
/// 自分の記録の上で決める (docs/spec/scheduler.mdの「眠りと起こし」)。
#[inline(always)]
pub fn first(entry: At, worker_0: bool, virtual_clock: bool) -> (e: Effect)
    ensures
        e == step_spec(Pc { at: entry, worker_0, virtual_clock }, unread()).1,
{
    step(Pc { at: entry, worker_0, virtual_clock }, none()).1
}

} // verus!
