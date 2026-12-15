//! ループ、空き、判定のカーネルのexplorer (docs/implementation/testing.mdの「`eml_steps`の検証」)。出荷する`plan::next`
//! 、`idle::step`、`verdict::step`、`Sleepers`と、cellの仕事の`Open`を呼ぶシェルのモデルのすべてのインターリーブを列挙
//! し、たどり着いたすべての状態で表明 (1) から (5) を、グラフ全体で (6) と (7) を確かめる。forkの仕事はテストの中の
//! モデルのdeckに置く。

use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasherDefault, DefaultHasher, Hash, Hasher};

use eml_steps::Label;
use eml_steps::open::Open;
use eml_steps::plan::{self, Facts, Root, RootState, Seat, Step};
use eml_steps::sleepers::Sleepers;
use eml_steps::{idle, verdict};

/// モデルのdeckの段の数。deckの段は、作った後はrunの終わりまで残る。
pub const LEVELS: usize = 3;

/// deckの語の2つの数え手。段`top..bottom`が差し出され、段`0..top`は取られてまだ済んでいない。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Word {
    pub top: u8,
    pub bottom: u8,
}

/// モデルのdeck: workerごとの語と、段ごとに1つの仕事の置き場。出荷するdeckは共有の盤の中のアトミックな語なので、
/// explorerが写してハッシュできる状態にはならない。そのため、同じ操作をここに書く。各関数は語への1つのアトミックな
/// 操作に当たり、`tests/kernel.rs`も呼べるように`pub`にする (docs/implementation/testing.mdの「`eml_steps`の検証」)。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Deck<J> {
    word: Word,
    /// 作った段の数。出荷するdeckでは、workerが初めてその段に着いたときに作る。
    made: u8,
    cells: [Option<J>; LEVELS],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Offer<J> {
    /// 仕事を置いた段。
    Done(u8),
    /// 段が足りない。持ち主は自分の欄の区間で`grow`し、もう一度差し出す。
    Grow(J),
    /// 取られた段をまだ済ませていない。
    Misuse(J),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Take<J> {
    Here(J),
    /// ほかのworkerが取った。持ち主は`Joined`を待ち、それを取る区間で`settle`する。
    Stolen,
    Misuse,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Read {
    Empty,
    /// 差し出された段がある。盗む側は、読んだ語で比較と交換を行う。
    Offered(Word),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Swap<J> {
    /// 取った段と、その仕事。
    Took(u8, J),
    /// 読みの後に語が変わった。何も変わっておらず、盗む側は同じ欄をまた訪れる。
    Raced,
}

impl<J: Copy> Deck<J> {
    pub fn new() -> Self {
        Deck {
            word: Word { top: 0, bottom: 0 },
            made: 0,
            cells: [None; LEVELS],
        }
    }

    pub fn word(&self) -> Word {
        self.word
    }

    /// 取られた段のjoinを済ませていない。そのときの語は`top == bottom + 1`である。
    pub fn owing(&self) -> bool {
        self.word.top > self.word.bottom
    }

    /// 段を1つ作る。段が尽きていれば偽である。
    pub fn grow(&mut self) -> bool {
        if usize::from(self.made) == LEVELS {
            return false;
        }
        self.made += 1;
        true
    }

    /// 持ち主のfork: 段`bottom`に仕事を書き、語に1を足す (`fetch_add`)。
    pub fn offer(&mut self, job: J) -> Offer<J> {
        if self.owing() {
            return Offer::Misuse(job);
        }
        if self.word.bottom == self.made {
            return Offer::Grow(job);
        }
        let level = self.word.bottom;
        self.cells[usize::from(level)] = Some(job);
        self.word.bottom += 1;
        Offer::Done(level)
    }

    /// 持ち主のjoin: 語から1を引き (`fetch_sub`)、前の値で決める。
    pub fn take(&mut self) -> Take<J> {
        if self.owing() || self.word.bottom == 0 {
            return Take::Misuse;
        }
        let old = self.word;
        self.word.bottom -= 1;
        if old.top < old.bottom {
            Take::Here(self.cells[usize::from(self.word.bottom)].take().unwrap())
        } else {
            Take::Stolen
        }
    }

    /// 盗む側の読み。訪れた欄の区間の中で、cellの仕事がないときに読む。
    pub fn read(&self) -> Read {
        if self.word.top < self.word.bottom {
            Read::Offered(self.word)
        } else {
            Read::Empty
        }
    }

    /// 盗む側の比較と交換: 語が読んだときのままなら`top`に1を足し、段`top`の仕事を取る。
    pub fn swap(&mut self, seen: Word) -> Swap<J> {
        assert!(seen.top < seen.bottom, "a swap without an offered level");
        if self.word != seen {
            return Swap::Raced;
        }
        let level = self.word.top;
        self.word.top += 1;
        Swap::Took(level, self.cells[usize::from(level)].take().unwrap())
    }

    /// 取られた段の`Joined`を取る区間で、`top`を1つ戻す (`fetch_sub`)。済ませる段がなければ偽である。
    pub fn settle(&mut self) -> bool {
        if !self.owing() {
            return false;
        }
        self.word.top -= 1;
        true
    }
}

type IdleStep = fn(idle::Pc, idle::Seen) -> (idle::Pc, idle::Effect);
type VerdictStep = fn(verdict::Pc, verdict::Seen) -> (verdict::Pc, verdict::Effect);

#[derive(Clone, Copy, Debug)]
struct Bound {
    workers: usize,
    main: bool,
    publishes: u8,
    /// 項目が上げてよい源: `TIMER`、`OPS`、`WAITERS`、`HOLDS`、`ROOT` (根を閉じること)。
    sources: u8,
    virtual_clock: bool,
    stop: bool,
    /// `looks`: モデルは何も見つけない`Inbox`を持つ。項目の後と、相手が知らせを取った後に送りの`NOTICE`が立ったときで
    /// ある。ループが偽の事実で始まるのは、どの境界でも同じである。
    looks: bool,
    /// `relay_all`: 中継はすべてのworkerに`NOTICE`を立ててすべてのworkerを起こし、メインのworkerのほかのどのworkerの
    /// `Inbox`もmailを取り、取ったworkerが待ち手の持ち主へ届ける。下ろせば、中継はworker 0だけを起こし、mailを取るのも
    /// worker 0だけである (docs/implementation/testing.mdの「`eml_steps`の検証」)。
    relay_all: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    Join,
    Cell,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Body {
    Main,
    Task,
    Job(u8),
}

/// 流れている項目と、まだ済ませていないjoinの仕事。段の順に持つ。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Item {
    task: Body,
    joins: [u8; LEVELS],
    depth: usize,
}

impl Item {
    fn pop(&mut self) {
        self.depth -= 1;
        self.joins[self.depth] = 0;
    }
}

/// driverの待ちかメインのworkerの`Park`が、自分で戻った理由。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Source {
    Timer,
    Ops,
    Event,
    Holds,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ctl {
    Loop,
    Item,
    /// 次に行う空きの効果と、その後のカーネルの状態。
    Kernel(idle::Pc, idle::Effect),
    /// 出す側は`Push`で仕事を積み、まだ`sleepers`と`searching`を読んでいない。シェルは2つを1つの呼び出しで行うが、
    /// モデルはその間のインターリーブも探す。
    Pushed(idle::Pc),
    /// 空きのカーネルの走査。ほかの欄の`start`番目から、1回の遷移で1つの欄を訪れる。ただし、forkを盗む訪れは読みと
    /// 比較と交換の2つの遷移で、`seen`はその間に読んだ語である。
    Scan {
        pc: idle::Pc,
        start: usize,
        done: usize,
        seen: Option<Word>,
    },
    Foreign {
        start: usize,
        done: usize,
        seen: Option<Word>,
    },
    Sleep(idle::Pc),
    /// 自分で戻った待ちの後で`running`に数え直した。源は次の遷移で下げる。
    Woke(idle::Pc, Source),
    Verdict {
        pc: verdict::Pc,
        effect: verdict::Effect,
        idle: idle::Pc,
    },
    Blocked {
        pc: verdict::Pc,
        effect: verdict::Effect,
        idle: idle::Pc,
    },
    VerdictWoke {
        pc: verdict::Pc,
        idle: idle::Pc,
        source: Option<(Source, usize)>,
    },
    JoinWait(u8),
    /// joinの待ちのcondvarでの待ち。workerが次に動くのは、自分の`Joined`の知らせか、ループを出るworkerがこの欄を訪れた後
    /// だけである (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    JoinBlocked(u8),
    /// ループを出るworkerが欄を順に終えている途中。欄`0..at`は訪れ終えている。`at`はシェルの`Run::leave`のループの添え字
    /// に当たる (docs/spec/scheduler.mdの「眠りと起こし」)。
    Leaving {
        at: usize,
    },
    Gone,
}

#[derive(Clone)]
struct W {
    ctl: Ctl,
    /// cellの仕事の一覧。
    open: Open<u8>,
    deck: Deck<u8>,
    sleeping: bool,
    woken: bool,
    places: u8,
    joined: u8,
    ready: u8,
    pass: u8,
    detached: bool,
    foreign: bool,
    looked: bool,
    own: bool,
    item: Option<Item>,
    taken: Option<u8>,
    /// 最後の項はほかのworkerから取った仕事だった。次の`Idle`の手順は入口`Search`から入る (シェルの`Pass.took`の写し)。
    took: bool,
    pushing: Option<u8>,
    target: Option<u32>,
    /// `other`: 次の`Delist`が読む事実。シェルと同じく、`Park`か眠りの出口で読み、`Delist`で使い切る。メインのworkerの
    /// 手順は`Delist`に来ないので、持たない。
    other: bool,
    /// `empty`: 次の`Inbox`は何も見つけない。項目の後 (workerはmailを1回見る) と、遅れて立った`NOTICE`が上げる。
    empty: bool,
    /// `ring`: このworkerが次の遷移で`NOTICE`を立てる相手。送りは区間の後でビットを立てるので、相手はもう知らせを取った
    /// かもしれない。
    ring: Option<usize>,
}

impl W {
    /// workerがループの外にいる。欄を終えている途中か、去った後である。
    fn out(&self) -> bool {
        matches!(self.ctl, Ctl::Leaving { .. } | Ctl::Gone)
    }

    fn listed(&self) -> bool {
        self.open.len() > 0 || self.deck.read() != Read::Empty
    }
}

const TIMER: u8 = 1;
const OPS: u8 = 2;
const WAITERS: u8 = 4;
const HOLDS: u8 = 8;
const ROOT: u8 = 16;
const NONE: u8 = 0;
const EVERY: u8 = TIMER | OPS | WAITERS | HOLDS | ROOT;

#[derive(Clone)]
struct State {
    w: Vec<W>,
    set: Sleepers,
    running: u8,
    sleepers: u8,
    searching: u8,
    jobs: [(usize, Kind); 4],
    published: u8,
    timer: Option<usize>,
    ops: Option<usize>,
    waiters: bool,
    /// 待ち手の源を上げた項目のworker。中継したmailを取ったworkerは、そこへ届ける。
    owner: u8,
    raised: u8,
    holds: bool,
    event: bool,
    mail: bool,
    notice: bool,
    relay: bool,
    root: RootState,
    closed: bool,
    stop: bool,
    stopped: bool,
    /// worker 0が判定の`Deadlock`を記録した。シェルの`Run::stopped`と同じく、worker 0だけが読む。
    deadlock: bool,
    owed: u8,
}

fn nothing() -> idle::Seen {
    idle::Seen {
        probe: false,
        popped: false,
        took: false,
        quiet: false,
        zero: false,
        other: false,
        present: false,
    }
}

fn no_reads() -> verdict::Seen {
    verdict::Seen {
        others_running: false,
        listed: false,
        timer: false,
        ops: false,
        signal_waiters: false,
        root: verdict::RootFact::Open,
        inbox: false,
        woken: false,
        mail: false,
        notice: false,
        stop: false,
        holds: false,
        owed: false,
        stalled: false,
    }
}

// 読むための関数を通してハッシュする。通し番号の数え手は、publishし積んだ仕事から決まるのでハッシュしない。`Open`に
// 足したフィールドは、ここに手で足す。
fn hash_open(open: &Open<u8>, h: &mut DefaultHasher) {
    let mut i = 0;
    while let Some(entry) = open.nth_cell(i) {
        entry.hash(h);
        i += 1;
    }
    i.hash(h);
}

impl State {
    fn new(b: &Bound) -> State {
        let slots = b.workers + usize::from(b.main);
        // 段を作ることは自分の欄の区間で、ほかの当事者はそれを読まない。そのため、モデルははじめにすべての段を作る
        let mut deck = Deck::new();
        while deck.grow() {}
        let w = W {
            ctl: Ctl::Loop,
            open: Open::new(),
            deck,
            sleeping: false,
            woken: false,
            places: 0,
            joined: 0,
            ready: 0,
            pass: 0,
            detached: false,
            foreign: false,
            looked: false,
            own: false,
            item: None,
            taken: None,
            took: false,
            pushing: None,
            target: None,
            other: false,
            empty: false,
            ring: None,
        };
        State {
            w: vec![w; slots],
            set: Sleepers::new(),
            running: slots as u8,
            sleepers: 0,
            searching: 0,
            jobs: [(0, Kind::Join); 4],
            published: 0,
            timer: None,
            ops: None,
            waiters: false,
            owner: 0,
            raised: 0,
            holds: false,
            event: b.main,
            mail: false,
            notice: false,
            relay: false,
            root: RootState::Main,
            closed: false,
            stop: false,
            stopped: false,
            deadlock: false,
            owed: 0,
        }
    }

    fn digest(&self) -> u128 {
        // パターンはすべてのフィールドを`..`なしで名指すので、後から足したフィールドは、ハッシュに入れるまでエラーか、
        // clippyが拒む使わない変数の警告になる。漏れたフィールドは、異なる状態を何の印もなく1つにしてしまう。
        let State {
            w,
            set,
            running,
            sleepers,
            searching,
            jobs,
            published,
            timer,
            ops,
            waiters,
            owner,
            raised,
            holds,
            event,
            mail,
            notice,
            relay,
            root,
            closed,
            stop,
            stopped,
            deadlock,
            owed,
        } = self;
        let mut halves = [0u64; 2];
        for (salt, half) in halves.iter_mut().enumerate() {
            let mut h = DefaultHasher::new();
            salt.hash(&mut h);
            for worker in w {
                let W {
                    ctl,
                    open,
                    deck,
                    sleeping,
                    woken,
                    places,
                    joined,
                    ready,
                    pass,
                    detached,
                    foreign,
                    looked,
                    own,
                    item,
                    taken,
                    took,
                    pushing,
                    target,
                    other,
                    empty,
                    ring,
                } = worker;
                ctl.hash(&mut h);
                hash_open(open, &mut h);
                deck.hash(&mut h);
                (sleeping, woken, places, joined, ready, pass).hash(&mut h);
                (detached, foreign, looked, own).hash(&mut h);
                (item, taken, took, pushing, target, other, empty, ring).hash(&mut h);
            }
            let mut i = 0;
            while let Some(k) = set.nth(i) {
                k.hash(&mut h);
                i += 1;
            }
            i.hash(&mut h);
            (running, sleepers, searching).hash(&mut h);
            (jobs, published, timer, ops, waiters, owner).hash(&mut h);
            (raised, holds, event, mail, notice).hash(&mut h);
            (relay, root, closed, stop, stopped, deadlock, owed).hash(&mut h);
            *half = h.finish();
        }
        (u128::from(halves[0]) << 64) | u128::from(halves[1])
    }

    fn summary(&self) -> String {
        let mut out = String::new();
        for (k, w) in self.w.iter().enumerate() {
            out += &format!(
                "  w{k} {:?} sl={} wk={} em={} ring={:?} open={} deck={}..{} ready={} pl={} jn={} item={:?}\n",
                w.ctl,
                w.sleeping,
                w.woken,
                w.empty,
                w.ring,
                w.open.len(),
                w.deck.word().top,
                w.deck.word().bottom,
                w.ready,
                w.places,
                w.joined,
                w.item.map(|i| i.task)
            );
        }
        out += &format!(
            "  run={} slp={} srch={} timer={:?} ops={:?} wait={} holds={} mail={} relay={} root={:?} closed={} stop={} dl={} owed={}\n",
            self.running,
            self.sleepers,
            self.searching,
            self.timer,
            self.ops,
            self.waiters,
            self.holds,
            self.mail,
            self.relay,
            self.root,
            self.closed,
            self.stop,
            self.deadlock,
            self.owed
        );
        out
    }

    fn count(&mut self) {
        self.running += 1;
    }

    fn uncount(&mut self) {
        self.running = self.running.checked_sub(1).expect("running underflows");
    }

    /// 起こしの受け渡し、`WakeZero`、中継、ループを出るworkerの訪れの起こし: 相手の欄の1つの区間。
    fn wake(&mut self, t: usize) {
        if self.w[t].out() {
            return;
        }
        self.w[t].woken = true;
        if self.w[t].sleeping {
            self.w[t].sleeping = false;
            self.count();
        }
    }

    /// `Joined`の知らせか、ループを出るworkerの訪れが、joinのcondvarでの待ちを終わらせる。
    fn unblock(&mut self, t: usize) {
        if let Ctl::JoinBlocked(j) = self.w[t].ctl {
            self.w[t].ctl = Ctl::JoinWait(j);
        }
    }

    /// 知らせの送り: 積むことと起こしの決定を、相手の欄の1つの区間で行う。`ring`なら、送り手は次の遷移で相手の
    /// `NOTICE`を立てる。
    fn notify(&mut self, by: usize, t: usize, joined: Option<u8>, ring: bool) {
        if ring {
            self.w[by].ring = Some(t);
        }
        match joined {
            Some(j) => {
                self.w[t].joined |= 1 << j;
                self.unblock(t);
            }
            None => self.w[t].places += 1,
        }
        if self.w[t].sleeping {
            self.w[t].woken = true;
            self.w[t].sleeping = false;
            self.count();
        }
    }

    /// 持ち主に渡す完了。driverを持つworkerならその場で、そうでなければ知らせとして渡す。
    fn deliver(&mut self, owner: usize, by: usize, ring: bool) {
        if owner == by {
            self.w[by].ready += 1;
        } else {
            self.notify(by, owner, None, ring);
        }
    }

    /// workerがループを出て、欄を順に終え始める。どのworkerも眠った形からは出ない。止めるビットを最初の訪れより前に立てる
    /// ので、終わった欄は止まりを意味し、モデルは欄ごとの終わりの印を持たない。workerが`running`から抜けるのは、すべての欄
    /// を訪れた後である (docs/spec/scheduler.mdの「眠りと起こし」)。
    fn leave(&mut self, k: usize) {
        assert!(!self.w[k].sleeping, "a worker leaves asleep");
        let w = &mut self.w[k];
        w.woken = false;
        w.ctl = Ctl::Leaving { at: 0 };
        w.places = 0;
        w.joined = 0;
        w.ready = 0;
        w.pass = 0;
        w.item = None;
        w.taken = None;
        w.pushing = None;
        w.target = None;
        w.other = false;
        w.empty = false;
        w.ring = None;
        self.stop = true;
    }

    fn inbox(&self, k: usize) -> bool {
        self.w[k].places > 0 || self.w[k].joined != 0
    }

    /// worker `k`が読む止まり。止めるビットか、自分が記録した止まりである。
    fn stopping(&self, k: usize) -> bool {
        self.stop || (k == 0 && self.deadlock)
    }

    /// 載った仕事: cellの仕事か、差し出されたfork。
    fn listed(&self) -> bool {
        self.w.iter().any(W::listed)
    }

    /// 判定の`Lists`が読む事実。出荷する判定と同じくcellの仕事だけを数え、deckは読まない。deckを見るのは表明 (1)、(2)、
    /// (5) で、眠ったworkerのdeckが空であることを確かめる。
    fn cells_listed(&self) -> bool {
        self.w.iter().any(|w| w.open.len() > 0)
    }

    /// 欄`j`を訪れるworkerが、読みと比較と交換の間にいる。その間は`j`のlockを持つので、ほかの訪れも、持ち主が
    /// `Joined`を取って`settle`する区間も、持ち主がcellの仕事を積む区間も入れない。どれも訪れが読んだ語かcellの一覧を
    /// 変える。`j`の区間のほかの手順はどちらにも触れないので除かない。持ち主の差し出しと取り戻しはlockを取らないので、
    /// その間にも進む。
    fn held(&self, j: usize) -> bool {
        self.w.iter().enumerate().any(|(t, w)| match w.ctl {
            Ctl::Scan {
                start,
                done,
                seen: Some(_),
                ..
            }
            | Ctl::Foreign {
                start,
                done,
                seen: Some(_),
            } => self.visited(t, start, done) == j,
            _ => false,
        })
    }

    /// 走査が`start`番目から`done`個を訪れ終えたworker `k`が、次に訪れる欄。
    fn visited(&self, k: usize, start: usize, done: usize) -> usize {
        let others = self.others(k);
        others[(start + done) % others.len()]
    }

    /// 走査する欄の次の欄から始めたときの順で並べた、ほかの欄。
    fn others(&self, k: usize) -> Vec<usize> {
        let n = self.w.len();
        (1..n).map(|d| (k + d) % n).collect()
    }

    fn all_asleep(&self) -> bool {
        self.w.iter().all(|w| w.sleeping || w.ctl == Ctl::Gone)
    }

    fn takers_asleep(&self, b: &Bound) -> bool {
        self.w[..b.workers]
            .iter()
            .all(|w| w.sleeping || w.ctl == Ctl::Gone)
    }

    /// 決めたがまだ行っていない起こし。積んだがまだ読んでいない出す側も数える。worker 0への中継の起こしは、そのmailが
    /// まだ取られていない間だけ数える。worker 0がループでmailを取った後は、その起こしは何も運ばない。
    fn in_flight(&self) -> bool {
        (self.relay && self.mail)
            || self.w.iter().any(|w| {
                matches!(
                    w.ctl,
                    Ctl::Pushed(_)
                        | Ctl::Kernel(
                            _,
                            idle::Effect::PassOn | idle::Effect::Wake | idle::Effect::WakeZero
                        )
                )
            })
    }

    fn sources_quiet(&self) -> bool {
        self.timer.is_none() && self.ops.is_none() && !self.waiters && !self.holds && !self.mail
    }

    /// 眠っているworkerの自分の待ちが、自分で戻ってよい源。
    fn own_source(&self, b: &Bound, k: usize) -> Option<Source> {
        let main = b.main && k == b.workers;
        if !b.virtual_clock && self.timer == Some(k) {
            Some(Source::Timer)
        } else if !b.virtual_clock && self.ops == Some(k) {
            Some(Source::Ops)
        } else if main && self.event {
            Some(Source::Event)
        } else if main && self.holds {
            Some(Source::Holds)
        } else {
            None
        }
    }

    fn lower(&mut self, k: usize, source: Source) {
        match source {
            Source::Timer => self.timer = None,
            Source::Ops => self.ops = None,
            Source::Event => self.event = false,
            Source::Holds => {}
        }
        self.w[k].ready += 1;
    }

    fn verdict_reads(&self, effect: verdict::Effect) -> verdict::Seen {
        let w = &self.w[0];
        match effect {
            verdict::Effect::Count => verdict::Seen {
                others_running: self.running != 0,
                ..no_reads()
            },
            verdict::Effect::Lists => verdict::Seen {
                listed: self.cells_listed(),
                ..no_reads()
            },
            verdict::Effect::Registry => verdict::Seen {
                timer: self.timer.is_some(),
                ops: self.ops.is_some(),
                signal_waiters: self.waiters,
                root: if self.closed {
                    verdict::RootFact::Closed
                } else {
                    verdict::RootFact::Open
                },
                ..no_reads()
            },
            verdict::Effect::Own => verdict::Seen {
                inbox: self.inbox(0),
                woken: w.woken,
                others_running: self.running != 0,
                mail: self.mail,
                notice: self.notice,
                stop: self.stopping(0),
                holds: self.holds,
                owed: self.owed != 0,
                ..no_reads()
            },
            _ => no_reads(),
        }
    }
}

#[derive(Default, Debug)]
struct Report {
    states: usize,
    labels: Vec<Label>,
    /// 比較と交換が`Raced`と答えた辺の数。
    raced: usize,
}

impl Report {
    fn note(&mut self, label: Label) {
        if !self.labels.contains(&label) {
            self.labels.push(label);
        }
    }
}

struct Explorer<'a> {
    b: &'a Bound,
    idle_step: IdleStep,
    verdict_step: VerdictStep,
    report: Report,
    out: Vec<State>,
    /// `out`の各状態を作った当事者。`moves`が当事者ごとに立てる。
    party: u8,
    parties: Vec<u8>,
}

impl Explorer<'_> {
    fn kernel(&self, s: &mut State, k: usize, pc: idle::Pc, seen: idle::Seen) {
        let (pc, effect) = (self.idle_step)(pc, seen);
        s.w[k].ctl = Ctl::Kernel(pc, effect);
    }

    fn verdict(
        &self,
        s: &mut State,
        pc: verdict::Pc,
        seen: verdict::Seen,
        idle: idle::Pc,
    ) -> Result<(), String> {
        let (pc, effect) = (self.verdict_step)(pc, seen);
        if matches!(
            effect,
            verdict::Effect::RootClosed | verdict::Effect::Deadlock | verdict::Effect::Advance
        ) {
            self.check_end(s, effect)?;
        }
        s.w[0].ctl = Ctl::Verdict { pc, effect, idle };
        Ok(())
    }

    /// 表明 (2) と (4)。判定が終わりか時計を進めることを決めるところで確かめる。
    fn check_end(&self, s: &State, effect: verdict::Effect) -> Result<(), String> {
        let job_runs = s.w.iter().any(|w| {
            w.taken.is_some()
                || matches!(
                    w.item,
                    Some(Item {
                        task: Body::Job(_),
                        ..
                    })
                )
        });
        if s.listed()
            || job_runs
            || s.w
                .iter()
                .any(|w| w.joined != 0 || matches!(w.ctl, Ctl::JoinWait(_) | Ctl::JoinBlocked(_)))
        {
            return Err(format!("(2) {effect:?} with work left"));
        }
        if !s.all_asleep() || s.in_flight() {
            return Err(format!(
                "(4) {effect:?} with a worker running or a wake in flight"
            ));
        }
        if effect == verdict::Effect::Deadlock && !s.sources_quiet() {
            return Err("(4) Deadlock with a source raised".into());
        }
        Ok(())
    }

    fn push(&mut self, s: State) {
        self.out.push(s);
        self.parties.push(self.party);
    }

    fn moves(&mut self, s: &State) -> Result<(), String> {
        for k in 0..s.w.len() {
            self.party = k as u8 | if s.w[k].ctl == Ctl::Item { ITEM } else { 0 };
            self.worker(s, k)?;
        }
        self.party = s.w.len() as u8;
        // 監視のスレッドの中継は2つの遷移である: mailとすべてのworkerの`NOTICE`、次にすべてのworkerの起こし
        // (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)
        if s.waiters && !s.relay {
            let mut t = s.clone();
            t.waiters = false;
            t.mail = true;
            t.notice = true;
            if self.b.relay_all {
                for w in t.w[1..].iter_mut().filter(|w| !w.out()) {
                    w.empty = true;
                }
            }
            t.relay = true;
            self.push(t);
        }
        if s.relay {
            let mut t = s.clone();
            t.relay = false;
            if self.b.relay_all {
                for k in 0..t.w.len() {
                    t.wake(k);
                }
            } else {
                t.wake(0);
            }
            self.push(t);
        }
        Ok(())
    }

    fn worker(&mut self, s: &State, k: usize) -> Result<(), String> {
        let b = self.b;
        let main = b.main && k == b.workers;
        let w = &s.w[k];
        if let Some(target) = w.ring {
            // 送りは項目の外でだけ起こるので、この歩みが (7) の進みの辺になることはない
            assert!(w.ctl != Ctl::Item, "a send from inside an item");
            // 送り手は区間の後で相手の`NOTICE`を立てる。worker 0ではそれが`notice`の事実で、ほかのworkerでは何も見つけない
            // `Inbox`になる
            let mut t = s.clone();
            t.w[k].ring = None;
            if target == 0 {
                t.notice = true;
            } else if !t.w[target].out() {
                t.w[target].empty = true;
            }
            self.push(t);
            return Ok(());
        }
        match w.ctl {
            Ctl::Gone => {}
            Ctl::Leaving { at } => {
                // 1回の遷移で欄を1つ、その欄の区間で終える (`Slot::close`)。その欄の眠った形とjoinの待ちが終わる。
                let mut t = s.clone();
                if at < t.w.len() {
                    t.wake(at);
                    t.unblock(at);
                    t.w[k].ctl = Ctl::Leaving { at: at + 1 };
                } else {
                    t.uncount();
                    t.w[k].ctl = Ctl::Gone;
                }
                self.push(t);
            }
            Ctl::Loop => self.loop_step(s, k, main),
            Ctl::Item => self.item(s, k, main),
            Ctl::Kernel(pc, effect) => self.idle_effect(s, k, pc, effect)?,
            Ctl::Pushed(pc) => {
                let mut t = s.clone();
                let probe = t.sleepers > 0 && t.searching == 0;
                self.kernel(&mut t, k, pc, idle::Seen { probe, ..nothing() });
                self.push(t);
            }
            Ctl::Scan {
                pc,
                start,
                done,
                seen,
            } => {
                let slot = s.visited(k, start, done);
                if seen.is_none() && s.held(slot) {
                    return Ok(());
                }
                let mut t = s.clone();
                match visit(&mut t, slot, seen) {
                    Visit::Took(j) => {
                        t.w[k].taken = Some(j);
                        self.kernel(
                            &mut t,
                            k,
                            pc,
                            idle::Seen {
                                took: true,
                                ..nothing()
                            },
                        );
                    }
                    Visit::Read(seen) => {
                        self.report.raced += usize::from(seen.is_none());
                        t.w[k].ctl = Ctl::Scan {
                            pc,
                            start,
                            done,
                            seen,
                        }
                    }
                    Visit::Empty if done + 1 == s.w.len() - 1 => {
                        self.kernel(&mut t, k, pc, nothing())
                    }
                    Visit::Empty => {
                        t.w[k].ctl = Ctl::Scan {
                            pc,
                            start,
                            done: done + 1,
                            seen: None,
                        }
                    }
                }
                self.push(t);
            }
            Ctl::Foreign { start, done, seen } => {
                let slot = s.visited(k, start, done);
                if seen.is_none() && s.held(slot) {
                    return Ok(());
                }
                let mut t = s.clone();
                match visit(&mut t, slot, seen) {
                    Visit::Took(j) => self.start_item(&mut t, k, Body::Job(j), true),
                    Visit::Read(seen) => {
                        self.report.raced += usize::from(seen.is_none());
                        t.w[k].ctl = Ctl::Foreign { start, done, seen }
                    }
                    Visit::Empty if done + 1 == s.w.len() - 1 => t.w[k].ctl = Ctl::Loop,
                    Visit::Empty => {
                        t.w[k].ctl = Ctl::Foreign {
                            start,
                            done: done + 1,
                            seen: None,
                        }
                    }
                }
                self.push(t);
            }
            Ctl::Sleep(pc) => {
                if !w.sleeping {
                    let mut t = s.clone();
                    t.w[k].woken = false;
                    if !main {
                        t.w[k].other = t.inbox(k) || t.stopping(k);
                    }
                    self.kernel(&mut t, k, pc, nothing());
                    self.push(t);
                } else if let Some(source) = s.own_source(b, k) {
                    let mut t = s.clone();
                    t.w[k].sleeping = false;
                    t.count();
                    t.w[k].ctl = Ctl::Woke(pc, source);
                    self.push(t);
                }
            }
            Ctl::Woke(pc, source) => {
                let mut t = s.clone();
                t.lower(k, source);
                if !main {
                    t.w[k].other = true;
                }
                self.kernel(&mut t, k, pc, nothing());
                self.push(t);
            }
            Ctl::Verdict { pc, effect, idle } => self.verdict_effect(s, pc, effect, idle)?,
            Ctl::Blocked { pc, effect, idle } => {
                if effect == verdict::Effect::Advance {
                    let mut t = s.clone();
                    if t.w[0].sleeping {
                        t.w[0].sleeping = false;
                        t.count();
                    }
                    let source = match (s.timer, s.ops) {
                        (Some(o), _) => Some((Source::Timer, o)),
                        (None, Some(o)) => Some((Source::Ops, o)),
                        (None, None) => None,
                    };
                    t.w[0].ctl = Ctl::VerdictWoke { pc, idle, source };
                    self.push(t);
                } else if !w.sleeping {
                    let mut t = s.clone();
                    self.verdict(&mut t, pc, no_reads(), idle)?;
                    self.push(t);
                } else if effect == verdict::Effect::WaitUntil
                    && let Some(source) = s.own_source(b, 0)
                {
                    let mut t = s.clone();
                    t.w[0].sleeping = false;
                    t.count();
                    t.w[0].ctl = Ctl::VerdictWoke {
                        pc,
                        idle,
                        source: Some((source, 0)),
                    };
                    self.push(t);
                }
            }
            Ctl::VerdictWoke { pc, idle, source } => {
                let mut t = s.clone();
                if let Some((source, owner)) = source {
                    match source {
                        Source::Timer => t.timer = None,
                        Source::Ops => t.ops = None,
                        Source::Event | Source::Holds => unreachable!(),
                    }
                    t.deliver(owner, 0, self.b.looks);
                }
                self.verdict(&mut t, pc, no_reads(), idle)?;
                self.push(t);
            }
            Ctl::JoinWait(j) => {
                if w.joined & (1 << j) != 0 {
                    // `Joined`を取る区間は自分の欄のlockを持つので、ほかのworkerの訪れが読みと比較と交換の間にいれば待つ
                    if s.held(k) {
                        return Ok(());
                    }
                    let mut t = s.clone();
                    assert!(
                        t.w[k].deck.settle(),
                        "a joined notice without a stolen fork"
                    );
                    t.w[k].joined &= !(1 << j);
                    t.w[k].item.as_mut().unwrap().pop();
                    t.w[k].ctl = Ctl::Item;
                    self.push(t);
                } else if s.stop {
                    let mut t = s.clone();
                    t.leave(k);
                    self.push(t);
                } else {
                    let mut t = s.clone();
                    t.w[k].ctl = Ctl::JoinBlocked(j);
                    self.push(t);
                }
            }
            Ctl::JoinBlocked(_) => {}
        }
        Ok(())
    }

    fn start_item(&self, t: &mut State, k: usize, task: Body, took: bool) {
        t.w[k].took = took;
        t.w[k].item = Some(Item {
            task,
            joins: [0; LEVELS],
            depth: 0,
        });
        t.w[k].ctl = Ctl::Item;
    }

    fn loop_step(&mut self, s: &State, k: usize, main: bool) {
        let w = &s.w[k];
        let seat = if k == 0 {
            Seat::Worker0
        } else if main {
            Seat::Main
        } else {
            Seat::Peer
        };
        let facts = Facts {
            seat,
            stop: s.stopping(k),
            root: if k == 0 { s.root } else { RootState::Open },
            inbox: s.inbox(k) || (k == 0 && (s.mail || s.notice)) || w.empty,
            pass: u64::from(w.pass),
            ready_empty: w.ready == 0,
            own: w.own,
            detached: w.detached,
            foreign: w.foreign,
            looked: w.looked,
        };
        let step = plan::next(facts);
        self.report.note(Label::Loop(step));
        let mut t = s.clone();
        match step {
            Step::Stop => t.leave(k),
            Step::Inbox => {
                let w = &mut t.w[k];
                w.ready += w.places;
                w.places = 0;
                if k == 0 {
                    t.notice = false;
                }
                // メインのworkerのほかのどのworkerの`Inbox`もmailを取り、取ったworkerが待ち手の持ち主へ届ける
                if t.mail && !main && (self.b.relay_all || k == 0) {
                    t.mail = false;
                    if self.b.relay_all {
                        t.deliver(usize::from(t.owner), k, self.b.looks);
                    } else {
                        t.w[k].ready += 1;
                    }
                }
                let w = &mut t.w[k];
                w.empty = false;
                w.pass = w.ready;
                w.detached = false;
                w.foreign = false;
                w.looked = false;
            }
            Step::Root(Root::Main) => self.start_item(&mut t, k, Body::Main, false),
            Step::Root(Root::Result) => {
                t.root = RootState::Done;
                t.w[k].took = false;
            }
            Step::Ready => {
                t.w[k].pass -= 1;
                t.w[k].ready -= 1;
                self.start_item(&mut t, k, Body::Task, false);
            }
            Step::Detached => {
                t.w[k].detached = true;
                match t.w[k].open.take_detached() {
                    Some(j) => self.start_item(&mut t, k, Body::Job(j), false),
                    None => t.w[k].own = false,
                }
            }
            Step::Foreign => {
                t.w[k].foreign = true;
                if s.w.len() == 1 {
                    self.push(t);
                    return;
                }
                for start in 0..s.w.len() - 1 {
                    let mut u = t.clone();
                    u.w[k].ctl = Ctl::Foreign {
                        start,
                        done: 0,
                        seen: None,
                    };
                    self.push(u);
                }
                return;
            }
            Step::Look => {
                t.w[k].looked = true;
                if self.b.virtual_clock {
                    if k == 0
                        && let Some(owner) = t.ops
                    {
                        t.ops = None;
                        t.deliver(owner, 0, self.b.looks);
                    }
                } else {
                    if t.timer == Some(k) {
                        t.lower(k, Source::Timer);
                    }
                    if t.ops == Some(k) {
                        t.lower(k, Source::Ops);
                    }
                }
            }
            Step::Idle => {
                let at = if std::mem::take(&mut t.w[k].took) {
                    idle::At::Search
                } else {
                    idle::At::Idle
                };
                let pc = idle::Pc {
                    at,
                    worker_0: k == 0,
                    virtual_clock: self.b.virtual_clock,
                };
                self.kernel(&mut t, k, pc, nothing());
            }
            Step::Return if k == 0 => t.leave(0),
            Step::Return => {
                let pc = idle::Pc {
                    at: idle::At::MainPark,
                    worker_0: false,
                    virtual_clock: self.b.virtual_clock,
                };
                self.kernel(&mut t, k, pc, nothing());
            }
        }
        self.push(t);
    }

    fn item(&mut self, s: &State, k: usize, main: bool) {
        let b = self.b;
        let item = s.w[k].item.unwrap();
        if s.published < b.publishes {
            for kind in [Kind::Join, Kind::Cell] {
                let mut t = s.clone();
                let j = t.published;
                t.jobs[usize::from(j)] = (k, kind);
                t.published += 1;
                t.w[k].pushing = Some(j);
                let pc = idle::Pc {
                    at: idle::At::Publish,
                    worker_0: k == 0,
                    virtual_clock: b.virtual_clock,
                };
                self.kernel(&mut t, k, pc, nothing());
                self.push(t);
            }
        }
        for (bit, raise) in [(TIMER, 0), (OPS, 1), (WAITERS, 2)] {
            if s.raised & bit == 0 && b.sources & bit != 0 {
                let mut t = s.clone();
                t.raised |= bit;
                match raise {
                    0 => t.timer = Some(k),
                    1 => t.ops = Some(k),
                    _ => {
                        t.waiters = true;
                        if b.relay_all {
                            t.owner = k as u8;
                        }
                    }
                }
                self.push(t);
            }
        }
        if s.root == RootState::Open && !s.closed && b.sources & ROOT != 0 {
            let mut t = s.clone();
            t.closed = true;
            self.push(t);
        }
        if main && s.raised & HOLDS == 0 && b.sources & HOLDS != 0 {
            let mut t = s.clone();
            t.raised |= HOLDS;
            t.holds = true;
            self.push(t);
        }
        if main && s.holds {
            let mut t = s.clone();
            t.holds = false;
            t.wake(0);
            self.push(t);
        }
        if b.stop && !s.stopped && s.w[k].listed() {
            let mut t = s.clone();
            t.stopped = true;
            t.leave(k);
            self.push(t);
        }
        let mut t = s.clone();
        if item.depth > 0 {
            let j = item.joins[item.depth - 1];
            match t.w[k].deck.take() {
                Take::Here(taken) => {
                    assert_eq!(taken, j);
                    t.w[k].item.as_mut().unwrap().pop();
                }
                Take::Stolen => t.w[k].ctl = Ctl::JoinWait(j),
                Take::Misuse => panic!("a join refused"),
            }
        } else {
            match item.task {
                Body::Job(j) if t.jobs[usize::from(j)].1 == Kind::Join => {
                    t.notify(k, t.jobs[usize::from(j)].0, Some(j), b.looks);
                }
                Body::Main => t.root = RootState::Open,
                _ => {}
            }
            t.w[k].item = None;
            t.w[k].ctl = Ctl::Loop;
            // 項目の後、workerはmailを1回見る。mailには、ほかのworkerだけが取る項目があるかもしれない
            if b.looks {
                let mut u = t.clone();
                u.w[k].empty = true;
                self.push(u);
            }
        }
        self.push(t);
    }

    fn idle_effect(
        &mut self,
        s: &State,
        k: usize,
        pc: idle::Pc,
        effect: idle::Effect,
    ) -> Result<(), String> {
        // cellの仕事を積むのは自分の欄の区間なので、ほかのworkerの訪れが読みと比較と交換の間にいれば待つ
        if effect == idle::Effect::Push
            && let Some(j) = s.w[k].pushing
            && s.jobs[usize::from(j)].1 == Kind::Cell
            && s.held(k)
        {
            return Ok(());
        }
        self.report.note(Label::Idle(effect));
        let mut t = s.clone();
        let mut seen = nothing();
        match effect {
            idle::Effect::Push => {
                let j = t.w[k].pushing.take().unwrap();
                match t.jobs[usize::from(j)].1 {
                    Kind::Join => {
                        let level = match t.w[k].deck.offer(j) {
                            Offer::Done(level) => level,
                            other => panic!("a fork refused: {other:?}"),
                        };
                        let item = t.w[k].item.as_mut().unwrap();
                        assert_eq!(usize::from(level), item.depth);
                        item.joins[item.depth] = j;
                        item.depth += 1;
                    }
                    Kind::Cell => {
                        t.w[k].open.push_cell(j).unwrap();
                        t.w[k].own = true;
                    }
                }
                t.w[k].ctl = Ctl::Pushed(pc);
                self.push(t);
                return Ok(());
            }
            idle::Effect::PassOn => {
                t.w[k].target = t.set.pop();
                seen.popped = t.w[k].target.is_some();
            }
            idle::Effect::Wake => {
                let target = t.w[k].target.take().unwrap();
                t.wake(target as usize);
            }
            idle::Effect::IncSleepers => t.sleepers += 1,
            idle::Effect::DecSleepers => {
                t.sleepers = t.sleepers.checked_sub(1).expect("sleepers underflows");
            }
            idle::Effect::IncSearching => t.searching += 1,
            idle::Effect::DecSearching => {
                t.searching = t.searching.checked_sub(1).expect("searching underflows");
            }
            idle::Effect::Enlist => {
                t.set.enlist(k as u32);
            }
            idle::Effect::Delist => {
                seen.present = t.set.delist(k as u32);
                seen.other = std::mem::take(&mut t.w[k].other);
            }
            idle::Effect::Scan => {
                if s.w.len() == 1 {
                    self.kernel(&mut t, k, pc, nothing());
                    self.push(t);
                    return Ok(());
                }
                for start in 0..s.w.len() - 1 {
                    let mut u = t.clone();
                    u.w[k].ctl = Ctl::Scan {
                        pc,
                        start,
                        done: 0,
                        seen: None,
                    };
                    self.push(u);
                }
                return Ok(());
            }
            // モデルは区間を1つのアトミックな遷移として扱う。区間の中のシェルの順番はkernelの説明にある
            idle::Effect::Park => {
                if t.w[k].woken || t.inbox(k) || t.stopping(k) {
                    t.w[k].woken = false;
                    if !(self.b.main && k == self.b.workers) {
                        t.w[k].other = t.inbox(k) || t.stopping(k);
                    }
                } else {
                    t.w[k].sleeping = true;
                    t.uncount();
                    seen.quiet = true;
                    seen.zero = t.running == 0;
                    if seen.zero && k != 0 {
                        t.owed += 1;
                    }
                }
            }
            idle::Effect::WakeZero => {
                t.wake(0);
                t.owed = t.owed.checked_sub(1).expect("owed underflows");
            }
            idle::Effect::Sleep if k == 0 => {
                let start = verdict::Pc {
                    at: verdict::At::Start,
                    virtual_clock: self.b.virtual_clock,
                    stalled: false,
                };
                self.verdict(&mut t, start, no_reads(), pc)?;
                self.push(t);
                return Ok(());
            }
            idle::Effect::Sleep => {
                t.w[k].ctl = Ctl::Sleep(pc);
                self.push(t);
                return Ok(());
            }
            // モデルは時計の値を持たないので、門はすぐに通る
            idle::Effect::Gate => {}
            idle::Effect::Work => {
                t.w[k].ctl = if let Some(j) = t.w[k].taken.take() {
                    self.start_item(&mut t, k, Body::Job(j), true);
                    Ctl::Item
                } else if t.w[k].item.is_some() {
                    Ctl::Item
                } else {
                    Ctl::Loop
                };
                self.push(t);
                return Ok(());
            }
        }
        self.kernel(&mut t, k, pc, seen);
        self.push(t);
        Ok(())
    }

    fn verdict_effect(
        &mut self,
        s: &State,
        pc: verdict::Pc,
        effect: verdict::Effect,
        idle: idle::Pc,
    ) -> Result<(), String> {
        self.report.note(Label::Verdict(effect));
        let mut t = s.clone();
        match effect {
            verdict::Effect::Count
            | verdict::Effect::Lists
            | verdict::Effect::Registry
            | verdict::Effect::Own => {
                let seen = s.verdict_reads(effect);
                self.verdict(&mut t, pc, seen, idle)?;
            }
            verdict::Effect::Wait | verdict::Effect::WaitUntil | verdict::Effect::Advance => {
                t.w[0].ctl = Ctl::Blocked { pc, effect, idle };
            }
            // カーネルの`Slot::end`: 判定を終えるどの効果でも眠った形を終える。止まりで終えた判定の後も、worker 0は空きの
            // 手順を終え、ループが止まりを読んで`Work`から出る
            verdict::Effect::Restart
            | verdict::Effect::RootClosed
            | verdict::Effect::Stop
            | verdict::Effect::Deadlock => {
                if t.w[0].sleeping {
                    t.w[0].sleeping = false;
                    t.count();
                }
                t.w[0].woken = false;
                match effect {
                    verdict::Effect::RootClosed => t.root = RootState::Closed,
                    // シェルは`end`の前に誤りを記録する
                    verdict::Effect::Deadlock => t.deadlock = true,
                    _ => {}
                }
                t.w[0].other = true;
                self.kernel(&mut t, 0, idle, nothing());
            }
        }
        self.push(t);
        Ok(())
    }
}

/// 1つの訪れの遷移の結果。
enum Visit {
    Took(u8),
    /// 差し出された段を読んだ。次の遷移が比較と交換である。`Raced`は読む前に戻すので`None`になる。
    Read(Option<Word>),
    Empty,
}

/// 欄`slot`への訪れの1つの遷移。`seen`がなければ区間に入り、cellの仕事があれば最も古いものを取り、なければ語を読む。
/// `seen`があれば比較と交換である。読みの後に持ち主が差し出すか取り戻せば`Raced`になり、盗む側は読む前の状態に戻る。
fn visit(t: &mut State, slot: usize, seen: Option<Word>) -> Visit {
    let w = &mut t.w[slot];
    match seen {
        None => match w.open.take_oldest() {
            Some((_, j)) => Visit::Took(j),
            None => match w.deck.read() {
                Read::Offered(word) => Visit::Read(Some(word)),
                Read::Empty => Visit::Empty,
            },
        },
        Some(word) => match w.deck.swap(word) {
            Swap::Took(level, j) => {
                assert_eq!(level, word.top);
                Visit::Took(j)
            }
            Swap::Raced => Visit::Read(None),
        },
    }
}

/// 表明 (1)。終わっていないrunのすべての状態で確かめる。
fn check_state(s: &State, b: &Bound) -> Result<(), String> {
    if !s.stop && s.listed() && s.takers_asleep(b) && !s.in_flight() {
        return Err("(1) a listed job with every taker asleep and no wake in flight".into());
    }
    Ok(())
}

/// 表明 (5): 根が閉じてすべてのworkerが眠った状態から、worker 0の判定を単独で、`stalled`を下ろしても立てても流すと、源が
/// 何であっても`RootClosed`で終わる。
fn check_root(s: &State, b: &Bound, verdict_step: VerdictStep) -> Result<(), String> {
    let in_verdict = matches!(s.w[0].ctl, Ctl::Verdict { .. } | Ctl::Blocked { .. });
    let own_quiet = !s.inbox(0) && !s.w[0].woken && !s.mail && !s.notice && s.owed == 0;
    if !(s.closed && !s.stop && in_verdict && s.all_asleep() && !s.in_flight() && own_quiet) {
        return Ok(());
    }
    if s.listed() {
        return Err("(5) a listed job with the root closed and every worker asleep".into());
    }
    for stalled in [false, true] {
        let mut pc = verdict::Pc {
            at: verdict::At::Start,
            virtual_clock: b.virtual_clock,
            stalled,
        };
        let mut seen = no_reads();
        loop {
            let (next, effect) = verdict_step(pc, seen);
            match effect {
                verdict::Effect::RootClosed => break,
                verdict::Effect::Count
                | verdict::Effect::Lists
                | verdict::Effect::Registry
                | verdict::Effect::Own => seen = s.verdict_reads(effect),
                other => return Err(format!("(5) the verdict alone ends in {other:?}")),
            }
            pc = next;
        }
    }
    Ok(())
}

/// digestはもう一様なので、集合はその下位のビットをハッシュに使う。
#[derive(Default)]
struct Low(u64);

impl Hasher for Low {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!()
    }

    fn write_u128(&mut self, n: u128) {
        self.0 = n as u64;
    }
}

fn explore(b: Bound, idle_step: IdleStep, verdict_step: VerdictStep) -> Result<Report, String> {
    let mut x = Explorer {
        b: &b,
        idle_step,
        verdict_step,
        report: Report::default(),
        out: Vec::new(),
        party: 0,
        parties: Vec::new(),
    };
    let start = State::new(&b);
    // 状態の番号をdigestから引き、辺を (元, 先) の組で持つ。
    let mut index: HashMap<u128, u32, BuildHasherDefault<Low>> = HashMap::default();
    let mut edges: Vec<(u32, u32)> = Vec::new();
    // 辺ごとにそれを進めた当事者を、状態ごとにそこで進める当事者の集合を持つ。
    let mut by: Vec<u8> = Vec::new();
    let mut enabled: Vec<u16> = Vec::new();
    index.insert(start.digest(), 0);
    // 各状態を親の番号とともに持つ。
    let mut all: Vec<(State, usize)> = vec![(start, usize::MAX)];
    let mut queue: VecDeque<usize> = VecDeque::from([0]);
    let path = |all: &Vec<(State, usize)>, mut i: usize| -> String {
        let mut lines = Vec::new();
        while i != usize::MAX {
            lines.push(all[i].0.summary());
            i = all[i].1;
        }
        lines.reverse();
        lines.join("\n")
    };
    while let Some(at) = queue.pop_front() {
        let s = all[at].0.clone();
        let fail = |e: String, all: &Vec<(State, usize)>| format!("{b:?}: {e}\n{}", path(all, at));
        check_root(&s, &b, verdict_step).map_err(|e| fail(e, &all))?;
        x.out.clear();
        x.parties.clear();
        x.moves(&s).map_err(|e| fail(e, &all))?;
        if x.out.is_empty() && s.w.iter().any(|w| w.ctl != Ctl::Gone) {
            return Err(fail(
                "(3) a stuck state that is not the end of the run".into(),
                &all,
            ));
        }
        if enabled.len() <= at {
            enabled.resize(at + 1, 0);
        }
        enabled[at] = x.parties.iter().fold(0, |m, &p| m | 1 << (p & !ITEM));
        let parties = std::mem::take(&mut x.parties);
        for (t, party) in std::mem::take(&mut x.out).into_iter().zip(parties) {
            if let Err(e) = check_state(&t, &b) {
                return Err(format!("{}\n{}", fail(e, &all), t.summary()));
            }
            let fresh = all.len() as u32;
            let to = *index.entry(t.digest()).or_insert(fresh);
            if to == fresh {
                all.push((t, at));
                queue.push_back(all.len() - 1);
            }
            edges.push((at as u32, to));
            by.push(party);
        }
    }
    let parties = all[0].0.w.len() + 1;
    let graph = Graph::new(all.len(), &edges, &by);
    if let Some(i) = cannot_end(&all, &graph) {
        return Err(format!(
            "{b:?}: (6) the run cannot end from a reached state\n{}",
            path(&all, i)
        ));
    }
    if let Some(cycle) = fair_cycle(&graph, &enabled, parties) {
        let steps: Vec<String> = cycle
            .iter()
            .map(|&(v, party)| format!("{}  by {}", all[v].0.summary(), party_name(party, parties)))
            .collect();
        return Err(format!(
            "{b:?}: (7) a fair cycle in which no item steps; the shortest through its first state:\n{}",
            steps.join("\n")
        ));
    }
    x.report.states = all.len();
    Ok(x.report)
}

/// 項目の手順の辺の印。その当事者が項目の中から進めた辺である。
const ITEM: u8 = 0x80;

fn party_name(party: u8, parties: usize) -> String {
    let k = party & !ITEM;
    if usize::from(k) + 1 == parties {
        "the environment".into()
    } else if party & ITEM != 0 {
        format!("w{k} (item)")
    } else {
        format!("w{k}")
    }
}

/// 幅優先で記録したグラフ。辺は元の番号の順に並べ、`first[v]..first[v + 1]`が`v`から出る辺である。
struct Graph {
    first: Vec<usize>,
    from: Vec<u32>,
    to: Vec<u32>,
    by: Vec<u8>,
}

impl Graph {
    fn new(n: usize, edges: &[(u32, u32)], by: &[u8]) -> Graph {
        let mut first = vec![0usize; n + 1];
        for &(from, _) in edges {
            first[from as usize + 1] += 1;
        }
        for i in 0..n {
            first[i + 1] += first[i];
        }
        let mut fill = first.clone();
        let (mut from, mut to, mut party) = (
            vec![0; edges.len()],
            vec![0; edges.len()],
            vec![0; edges.len()],
        );
        for (&(f, t), &p) in edges.iter().zip(by) {
            let e = fill[f as usize];
            fill[f as usize] += 1;
            (from[e], to[e], party[e]) = (f, t, p);
        }
        Graph {
            first,
            from,
            to,
            by: party,
        }
    }

    fn len(&self) -> usize {
        self.first.len() - 1
    }

    fn out(&self, v: usize) -> std::ops::Range<usize> {
        self.first[v]..self.first[v + 1]
    }
}

/// 表明 (6): たどり着いたすべての状態から、すべてのworkerが抜けた状態にたどり着ける。終わりの状態から辺を逆にたどって
/// 印を付け、印のない最初の状態を番号の順で返す。
fn cannot_end(all: &[(State, usize)], graph: &Graph) -> Option<usize> {
    let mut into = vec![0usize; graph.len() + 1];
    for &to in &graph.to {
        into[to as usize + 1] += 1;
    }
    for i in 0..graph.len() {
        into[i + 1] += into[i];
    }
    let mut fill = into.clone();
    let mut sources = vec![0u32; graph.to.len()];
    for (&from, &to) in graph.from.iter().zip(&graph.to) {
        sources[fill[to as usize]] = from;
        fill[to as usize] += 1;
    }
    let mut marked = vec![false; all.len()];
    let mut work: Vec<usize> = Vec::new();
    for (i, (s, _)) in all.iter().enumerate() {
        if s.w.iter().all(|w| w.ctl == Ctl::Gone) {
            marked[i] = true;
            work.push(i);
        }
    }
    while let Some(to) = work.pop() {
        for &from in &sources[into[to]..into[to + 1]] {
            if !marked[from as usize] {
                marked[from as usize] = true;
                work.push(from as usize);
            }
        }
    }
    marked.iter().position(|&m| !m)
}

/// 表明 (7): どの項目も進まず、進めるままの当事者がどれも進み続ける終わらない実行はない。当事者は各workerの欄と環境で
/// ある。項目の手順の辺を除いたグラフの強連結成分のうち、中に辺を持ち、どの当事者も成分の中の辺を進めるか、成分のどこか
/// の状態で何も進められないものがあれば、その最初の状態を通る最短の輪を、各歩みの当事者とともに返す。極大の成分だけを
/// 見れば、当事者についての弱い公平さには足りる。
fn fair_cycle(graph: &Graph, enabled: &[u16], parties: usize) -> Option<Vec<(usize, u8)>> {
    let n = graph.len();
    let kept = |e: usize| graph.by[e] & ITEM == 0;
    let comp = components(graph, &kept);
    let comps = comp.iter().map(|&c| c as usize + 1).max().unwrap_or(0);
    let mut stepped = vec![0u16; comps];
    let mut inner = vec![false; comps];
    let mut stuck = vec![0u16; comps];
    let mut least = vec![usize::MAX; comps];
    for v in 0..n {
        let c = comp[v] as usize;
        stuck[c] |= !enabled[v];
        least[c] = least[c].min(v);
        for e in graph.out(v) {
            if kept(e) && comp[graph.to[e] as usize] as usize == c {
                inner[c] = true;
                stepped[c] |= 1 << graph.by[e];
            }
        }
    }
    let every = (1u16 << parties) - 1;
    let c = (0..comps)
        .filter(|&c| inner[c] && (stepped[c] | stuck[c]) & every == every)
        .min_by_key(|&c| least[c])?;
    let start = least[c];
    let mut prev: Vec<Option<(usize, u8)>> = vec![None; n];
    let mut queue = VecDeque::from([start]);
    let mut last = None;
    'search: while let Some(v) = queue.pop_front() {
        for e in graph.out(v) {
            let w = graph.to[e] as usize;
            if !kept(e) || comp[w] as usize != c {
                continue;
            }
            if w == start {
                last = Some((v, graph.by[e]));
                break 'search;
            }
            if prev[w].is_none() {
                prev[w] = Some((v, graph.by[e]));
                queue.push_back(w);
            }
        }
    }
    let mut cycle = Vec::new();
    let (mut v, mut party) = last?;
    loop {
        cycle.push((v, party));
        if v == start {
            break;
        }
        (v, party) = prev[v]?;
    }
    cycle.reverse();
    Some(cycle)
}

/// `kept`の辺だけのグラフの強連結成分の番号 (Tarjanの方法を、呼び出しのスタックを持って繰り返しで行う)。
fn components(graph: &Graph, kept: &dyn Fn(usize) -> bool) -> Vec<u32> {
    const NONE: u32 = u32::MAX;
    let n = graph.len();
    let mut index = vec![NONE; n];
    let mut low = vec![0u32; n];
    let mut comp = vec![NONE; n];
    let mut on = vec![false; n];
    let mut stack: Vec<u32> = Vec::new();
    let mut call: Vec<(usize, usize)> = Vec::new();
    let (mut next, mut comps) = (0u32, 0u32);
    for root in 0..n {
        if index[root] != NONE {
            continue;
        }
        macro_rules! enter {
            ($v:expr) => {{
                let v = $v;
                index[v] = next;
                low[v] = next;
                next += 1;
                stack.push(v as u32);
                on[v] = true;
                call.push((v, graph.first[v]));
            }};
        }
        enter!(root);
        while let Some(&mut (v, ref mut e)) = call.last_mut() {
            if *e < graph.first[v + 1] {
                let edge = *e;
                *e += 1;
                if !kept(edge) {
                    continue;
                }
                let w = graph.to[edge] as usize;
                if index[w] == NONE {
                    enter!(w);
                } else if on[w] {
                    low[v] = low[v].min(index[w]);
                }
            } else {
                call.pop();
                if let Some(&(u, _)) = call.last() {
                    low[u] = low[u].min(low[v]);
                }
                if low[v] == index[v] {
                    loop {
                        let w = stack.pop().unwrap() as usize;
                        on[w] = false;
                        comp[w] = comps;
                        if w == v {
                            break;
                        }
                    }
                    comps += 1;
                }
            }
        }
    }
    comp
}

fn bound(workers: usize, main: bool, publishes: u8, sources: u8) -> Bound {
    Bound {
        workers,
        main,
        publishes,
        sources,
        virtual_clock: true,
        stop: false,
        looks: true,
        relay_all: true,
    }
}

/// 出荷するカーネルの上で、境界を仮想の時計と本物の時計で幅優先に流したときの状態の数。
fn both_clocks(b: Bound) -> [usize; 2] {
    [true, false].map(|virtual_clock| breadth(Bound { virtual_clock, ..b }))
}

#[test]
fn two_workers_two_publishes() {
    let reports = [true, false].map(|virtual_clock| {
        let b = Bound {
            virtual_clock,
            ..bound(2, false, 2, NONE)
        };
        explore(b, idle::step, verdict::step).unwrap()
    });
    assert_eq!(reports.each_ref().map(|r| r.states), [51_177, 51_885]);
    // 盗む側の読みと比較と交換の間に持ち主が進み、`Raced`になる実行がある
    assert!(reports.iter().all(|r| r.raced > 0), "{reports:?}");
}

fn breadth(b: Bound) -> usize {
    explore(b, idle::step, verdict::step).unwrap().states
}

#[test]
fn two_workers_with_every_source_virtual() {
    assert_eq!(breadth(bound(2, false, 0, EVERY)), 120_516);
}

#[test]
fn two_workers_with_every_source_real() {
    let b = Bound {
        virtual_clock: false,
        ..bound(2, false, 0, EVERY)
    };
    assert_eq!(breadth(b), 129_089);
}

#[test]
fn the_main_worker_parks_and_returns() {
    assert_eq!(both_clocks(bound(2, true, 0, NONE)), [15_330, 14_859]);
}

#[test]
fn a_stopped_worker_with_a_listed_job() {
    let b = Bound {
        stop: true,
        ..bound(2, false, 2, NONE)
    };
    assert_eq!(both_clocks(b), [59_333, 59_865]);
}

#[test]
fn the_labels_are_the_kernel_alphabet() {
    let runs = [
        bound(2, false, 1, NONE),
        Bound {
            virtual_clock: false,
            ..bound(2, false, 1, NONE)
        },
        bound(2, false, 0, TIMER | ROOT),
        Bound {
            stop: true,
            ..bound(1, true, 1, NONE)
        },
    ];
    let mut labels: Vec<Label> = Vec::new();
    let mut counts = Vec::new();
    for b in runs {
        let report = explore(b, idle::step, verdict::step).unwrap();
        counts.push(report.states);
        for label in report.labels {
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
    }
    let missing: Vec<&Label> = Label::ALL.iter().filter(|l| !labels.contains(l)).collect();
    assert_eq!(missing, Vec::<&Label>::new());
    assert_eq!(labels.len(), Label::ALL.len());
    assert_eq!(counts, [6_164, 6_299, 1_000, 8_690]);
}

/// `Push`の読みにいつも`probe = false`と答えるシェル。publishしても起こしを渡さない。
fn without_probe(pc: idle::Pc, seen: idle::Seen) -> (idle::Pc, idle::Effect) {
    if pc.at == idle::At::Pushed {
        idle::step(
            pc,
            idle::Seen {
                probe: false,
                ..seen
            },
        )
    } else {
        idle::step(pc, seen)
    }
}

#[test]
fn a_dropped_probe_is_found() {
    // ほかの出す側はどれも眠る前に自分の仕事を取り戻すので、`Push`の読みに頼るのはメインのworkerのpublishだけである。
    let b = bound(1, true, 1, NONE);
    let shipped = explore(b, idle::step, verdict::step).unwrap();
    assert_eq!(shipped.states, 7_456);
    let found = explore(b, without_probe, verdict::step).unwrap_err();
    assert!(found.contains("(1)"), "{found}");
}

/// `owed`を読まない判定のシェル。
fn without_owed(pc: verdict::Pc, seen: verdict::Seen) -> (verdict::Pc, verdict::Effect) {
    verdict::step(
        pc,
        verdict::Seen {
            owed: false,
            ..seen
        },
    )
}

#[test]
fn an_ignored_owed_is_found() {
    let found = explore(bound(2, false, 0, NONE), idle::step, without_owed).unwrap_err();
    assert!(found.contains("(4)"), "{found}");
}

/// kernelが`WaitUntil`で待つところでループに戻る判定のシェル。
fn never_waits(pc: verdict::Pc, seen: verdict::Seen) -> (verdict::Pc, verdict::Effect) {
    let (next, effect) = verdict::step(pc, seen);
    if effect == verdict::Effect::WaitUntil {
        (
            verdict::Pc {
                at: verdict::At::End,
                ..next
            },
            verdict::Effect::Restart,
        )
    } else {
        (next, effect)
    }
}

#[test]
fn a_verdict_that_never_waits_is_found() {
    let b = Bound {
        virtual_clock: false,
        ..bound(1, true, 1, TIMER)
    };
    let shipped = explore(b, idle::step, verdict::step).unwrap();
    assert_eq!(shipped.states, 23_669);
    let found = explore(b, idle::step, never_waits).unwrap_err();
    assert!(found.contains("(6)"), "{found}");
}

/// `Delist`で`present`を偽と読むカーネルのシェル。ほかの仕事を持って眠りを抜けたworkerは、いつも起こしを渡す。
fn always_passes(pc: idle::Pc, seen: idle::Seen) -> (idle::Pc, idle::Effect) {
    idle::step(
        pc,
        idle::Seen {
            present: false,
            ..seen
        },
    )
}

#[test]
fn a_wake_passed_on_without_one_taken_is_found() {
    let found = explore(bound(2, false, 0, EVERY), always_passes, verdict::step).unwrap_err();
    assert!(found.contains("(7)"), "{found}");
}

#[test]
fn the_main_worker_holds() {
    assert_eq!(
        both_clocks(bound(1, true, 0, HOLDS | ROOT | TIMER)),
        [23_821, 14_004]
    );
}

/// 何も見つけない`Inbox`を持たない境界 (`looks`を下ろす)。
fn plain(workers: usize, main: bool, publishes: u8, sources: u8) -> Bound {
    Bound {
        looks: false,
        relay_all: false,
        ..bound(workers, main, publishes, sources)
    }
}

/// 中継がworker 0だけを起こす、境界`b`。
fn worker_0_relay(b: Bound) -> Bound {
    Bound {
        relay_all: false,
        ..b
    }
}

fn stopping(b: Bound) -> Bound {
    Bound { stop: true, ..b }
}

/// 中くらいの境界を幅優先に流し、publishがすべての源と出会うところでも (6) と (7) を確かめる。
#[test]
#[ignore = "exhaustive"]
fn exhaustive_the_end_stays_reachable() {
    assert_eq!(
        both_clocks(bound(2, false, 1, EVERY)),
        [3_718_884, 3_772_898]
    );
}

/// メインのworkerの横ですべての源を幅優先に流し、(6) と (7) も確かめる。7 GBほど要るので、手で流す。
#[test]
#[ignore = "long"]
fn long_the_main_worker_keeps_progress() {
    assert_eq!(
        both_clocks(worker_0_relay(bound(2, true, 0, EVERY))),
        [8_157_020, 4_855_534]
    );
}

/// 止まるworkerのいる、取る側が3つの境界。証明が述べない進みと、すべての欄が終わる前の状態を、2つの取る側より広い境界で
/// 確かめる。(6) と (7) も確かめる。
#[test]
#[ignore = "exhaustive"]
fn exhaustive_three_workers_keep_progress_past_a_stop() {
    assert_eq!(
        both_clocks(stopping(bound(3, false, 1, NONE))),
        [780_610, 778_592]
    );
}

/// 同じ境界でpublishを2回にし、何も見つけない`Inbox`を持たない。約6 GBを使うので、手で流す。
#[test]
#[ignore = "long"]
fn long_three_workers_keep_progress_with_two_publishes() {
    assert_eq!(
        both_clocks(stopping(plain(3, false, 2, NONE))),
        [6_871_783, 6_755_820]
    );
}
