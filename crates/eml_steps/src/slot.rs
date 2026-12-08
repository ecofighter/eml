//! workerの欄のうち、シェルのlockの下にあるもの: 受け箱、開いた一覧、眠った形の印 (docs/implementation/architecture.md
//! の「`eml_steps`の内部」)。

use std::sync::Arc;
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::board::{At, Board};
use crate::open::Open;

verus! {

/// 区間の後にシェルが鳴らすもの。区間の中で、眠った形を変える前に決める。
#[must_use]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ring {
    Quiet,
    /// 区間がworkerを眠った形から出した: 欄の条件変数とworkerのwakerを鳴らす。
    Sleeper,
    /// workerは`wait_join`で欄の条件変数を待つ: それだけを鳴らす。
    Joiner,
}

/// `Park`の答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parked {
    Misuse,
    /// 取る側 (メインのworkerでないworker) の自分の一覧に仕事がある: ループは仕事を載せたまま眠らせようとした。
    Listed,
    /// 何かがあった: `woken`を下ろし、workerは起きたままである。`other`: 受け箱に知らせがあるか、止まりがある。
    Awake { other: bool },
    Slept,
    /// workerは眠り、`running`を0にした。worker 0のほかのworkerは`WakeZero`を負う。
    Zero,
}

/// 眠りの出口の答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit {
    Misuse,
    /// まだ眠った形にある: 欄の条件変数で待ち、また呼ぶ。
    Asleep,
    /// 眠りを終えた。`other`: 受け箱に知らせがあるか、止まりがある。
    Woke { other: bool },
}

/// 時計の門の答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gate {
    Misuse,
    /// worker 0が時計を持つ: worker 0の欄の条件変数で待ち、また呼ぶ。
    Held,
    Passed,
}

/// 出すことの答え。`Done`と`PassOn`は仕事の通し番号を持つ。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Published {
    Misuse,
    /// 通し番号を使い切っていて、仕事は載らなかった。
    Full,
    /// 載せた。眠ったworkerがいないか、探すworkerがいる。
    Done(u64),
    /// 載せた。眠ったworkerがいて探すworkerがいないので、出す側は起こしを渡す。
    PassOn(u64),
}

/// 判定の`Own`の1つ目の呼び出しが読んだもの。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Own {
    pub inbox: bool,
    pub woken: bool,
    pub others_running: bool,
    pub owed: bool,
    pub holds: bool,
}

/// 欄の、シェルのlockの下にある部分。シェルは自分の`Mutex`に入れて持つ。`N`は知らせ、`J`は仕事である。
pub struct Slot<N, J> {
    board: Arc<Board>,
    k: usize,
    /// workerが眠った形にあり、`running`に数えられていない。
    sleeping: bool,
    /// 誰かがworkerを起こした。workerは次の`Park`か眠りの出口でこれを下ろす。
    woken: bool,
    /// workerは`wait_join`の中で欄の条件変数を待つ。`running`には数えられたままである。
    joining: bool,
    /// worker 0の欄だけ: worker 0が仮想の時計を持つ。
    advancing: bool,
    inbox: Vec<N>,
    open: Open<J>,
}

impl<N, J> Slot<N, J> {
    pub closed spec fn wf(&self) -> bool {
        &&& self.k < self.board.workers()
        &&& self.open.wf()
    }

    pub(crate) fn fresh(board: Arc<Board>, k: usize) -> (r: Self)
        requires
            k < board.workers(),
        ensures
            r.wf(),
    {
        Slot {
            board,
            k,
            sleeping: false,
            woken: false,
            joining: false,
            advancing: false,
            inbox: Vec::new(),
            open: Open::new(),
        }
    }

    fn ring(&self) -> Ring {
        if self.sleeping {
            Ring::Sleeper
        } else if self.joining {
            Ring::Joiner
        } else {
            Ring::Quiet
        }
    }

    /// `woken`を立て、眠った形なら形を終えて`running`に数える。
    fn rouse(&mut self) -> (r: Ring)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).board == old(self).board,
            final(self).k == old(self).k,
    {
        let ring = self.ring();
        self.woken = true;
        if self.sleeping {
            self.sleeping = false;
            self.board.running_add();
        }
        ring
    }

    /// 欄の一覧の長さを、同じ区間で`listed`に書く。
    fn listed(&self)
        requires
            self.wf(),
    {
        self.board.list(self.k, self.open.len());
    }

    /// このworkerを起こす。どのスレッドからもいつでも呼べる。
    pub fn wake(&mut self) -> Ring
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        self.rouse()
    }

    /// このworkerの受け箱に`notice`を積む。眠った形なら`woken`を立て、形を終えて`running`に数える。どのスレッドからも
    /// いつでも呼べる。
    pub fn send(&mut self, notice: N) -> Ring
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        self.inbox.push(notice);
        if self.sleeping {
            self.rouse()
        } else {
            self.ring()
        }
    }

    /// 受け箱の知らせを、届いた順にすべて取る。
    pub fn take_notices(&mut self) -> Vec<N>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let mut out = Vec::new();
        std::mem::swap(&mut self.inbox, &mut out);
        out
    }

    /// 受け箱の知らせ。届いた順である。
    pub fn notices(&self) -> &[N] {
        self.inbox.as_slice()
    }

    /// `wait_join`の待ちに入る。
    pub fn join_begin(&mut self)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        self.joining = true;
    }

    /// `wait_join`の待ちを止まりで出る。
    pub fn join_stop(&mut self)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        self.joining = false;
    }

    /// `wait_join`の待ちを、受け箱の`at`番目の知らせを取って出る。`None`: そこに知らせはない。
    pub fn join_take(&mut self, at: usize) -> Option<N>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if at >= self.inbox.len() {
            return None;
        }
        self.joining = false;
        Some(self.inbox.remove(at))
    }

    /// 開いた一覧の仕事の数。
    pub fn open_len(&self) -> u64
        requires
            self.wf(),
    {
        self.open.len()
    }

    /// 自分の一覧の最も新しいjoinの仕事の通し番号。
    pub fn newest_join(&self) -> Option<u64>
        requires
            self.wf(),
    {
        self.open.newest_join()
    }

    /// joinが自分の仕事 (通し番号`serial`) を取る。
    #[inline]
    pub fn take_own(&mut self, serial: u64) -> Option<J>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let r = self.open.take_own(serial);
        self.listed();
        r
    }

    /// ループの`Detached`: 自分の一覧の最も古いセルの仕事を取る。
    pub fn take_detached(&mut self) -> Option<J>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let r = self.open.take_detached();
        self.listed();
        r
    }

    /// worker `k`の走査がこの欄を訪れ、最も古い仕事を取る。`None`は誤用で、`Some(None)`は何もなかった。
    pub fn scan_visit(&mut self, k: usize) -> Option<Option<(u64, J)>>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let (v, Tracked(po)) = self.board.pick(k);
        match v {
            At::Work => {},
            At::Out => {
                return None;
            },
            other => {
                self.board.place(k, other, Tracked(po));
                return None;
            },
        }
        let r = self.open.take_oldest();
        self.listed();
        self.board.place(k, At::Work, Tracked(po));
        Some(r)
    }

    /// 欄の持ち主が、項の中から`job`を出す (`join`ならjoinの仕事、そうでなければセルの仕事)。1つの区間で仕事を積んで
    /// `listed`を書き、眠ったworkerがいて探すworkerがいないかを1回の読みで読む。
    #[inline]
    pub fn publish(&mut self, job: J, join: bool) -> Published
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let (v, Tracked(po)) = self.board.pick(self.k);
        match v {
            At::Work => {},
            At::Out => {
                return Published::Misuse;
            },
            other => {
                self.board.place(self.k, other, Tracked(po));
                return Published::Misuse;
            },
        }
        let pushed = if join {
            self.open.push_join(job)
        } else {
            self.open.push_cell(job)
        };
        self.listed();
        let r = match pushed {
            None => Published::Full,
            Some(serial) => if self.board.probe() {
                Published::PassOn(serial)
            } else {
                Published::Done(serial)
            },
        };
        self.board.place(self.k, At::Work, Tracked(po));
        r
    }

    /// `Park`。受け箱、`woken`、止まり (`stopping`) を読み直す。どれかがあれば`woken`を下ろして答える。取る側 (メインの
    /// workerでないworker) は自分の一覧に仕事があれば眠らない。どれも静かなら眠った形になり、`running`から抜ける。worker 0のほかのworkerは、`running`を減らす前に`owed`を上げ、減らしても0に
    /// ならなかったら下げ直す。`Own`は`running`、次に`owed`を読むので、減らした後に上げると、どちらも0でworker 0がまだ
    /// 起こされていない瞬間が残るからである (docs/spec/scheduler.mdの「眠りと起こし」)。
    pub fn park(&mut self, stopping: bool) -> Parked
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        let (v, Tracked(po)) = self.board.pick(k);
        match v {
            At::Work => {},
            // 起こしが眠った形を終えたworkerは、眠りの出口の前にまたparkしてよい。そのparkは`woken`を読んで断る
            At::Slept if !self.sleeping => {},
            At::Out => {
                return Parked::Misuse;
            },
            other => {
                self.board.place(k, other, Tracked(po));
                return Parked::Misuse;
            },
        }
        if self.woken || !self.inbox.is_empty() || stopping {
            self.woken = false;
            self.board.place(k, At::Work, Tracked(po));
            return Parked::Awake { other: !self.inbox.is_empty() || stopping };
        }
        if (k == 0 || k != self.board.main()) && self.open.len() != 0 {
            self.board.place(k, At::Work, Tracked(po));
            return Parked::Listed;
        }
        self.sleeping = true;
        if k == 0 {
            let before = self.board.running_sub();
            self.board.place(k, At::Judging, Tracked(po));
            return if before == 1 {
                Parked::Zero
            } else {
                Parked::Slept
            };
        }
        self.board.owed_add();
        let before = self.board.running_sub();
        if before == 1 {
            self.board.place(k, At::Owing, Tracked(po));
            return Parked::Zero;
        }
        self.board.owed_sub();
        self.board.place(k, At::Slept, Tracked(po));
        Parked::Slept
    }

    /// worker `k`の`WakeZero`。worker 0の欄で、`wake`と同じくworker 0を起こし、それから`owed`を下げる。`None`は誤用で
    /// ある。
    pub fn wake_zero(&mut self, k: usize) -> Option<Ring>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let (v, Tracked(po)) = self.board.pick(k);
        match v {
            At::Owing => {},
            At::Out => {
                return None;
            },
            other => {
                self.board.place(k, other, Tracked(po));
                return None;
            },
        }
        let ring = self.rouse();
        self.board.owed_sub();
        self.board.place(k, At::Slept, Tracked(po));
        Some(ring)
    }

    /// worker 0のほかのworkerの眠りの出口。眠った形が終わっていれば`woken`を下ろす。仮想の時計では、workerは次に時計の
    /// 門を通る。`stopping`は止まりがあるかである。
    pub fn sleep_exit(&mut self, stopping: bool) -> Exit
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k == 0 {
            return Exit::Misuse;
        }
        if self.sleeping {
            return Exit::Asleep;
        }
        let (v, Tracked(po)) = self.board.pick(self.k);
        match v {
            At::Slept => {},
            At::Out => {
                return Exit::Misuse;
            },
            other => {
                self.board.place(self.k, other, Tracked(po));
                return Exit::Misuse;
            },
        }
        self.woken = false;
        let to = if self.board.virt() {
            At::Risen
        } else {
            At::Work
        };
        self.board.place(self.k, to, Tracked(po));
        Exit::Woke { other: !self.inbox.is_empty() || stopping }
    }

    /// driverの待ちが戻った後の区間。まだ眠った形なら、待ちは自分で戻ったので、形を終えて`running`に数える。`woken`を
    /// 下ろし、待ちが自分で戻ったか、受け箱に知らせがあるか、止まり (`stopping`) があるかを返す。worker 0では判定の
    /// 待ちの後で、位置は変わらない。`None`は誤用である。
    pub fn woke(&mut self, stopping: bool) -> Option<bool>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        let (v, Tracked(po)) = self.board.pick(k);
        let to = match v {
            At::Slept if k != 0 => if self.board.virt() {
                At::Risen
            } else {
                At::Work
            },
            At::Judging if k == 0 => At::Judging,
            At::Owned { quiet } if k == 0 => At::Owned { quiet },
            At::Holding if k == 0 => At::Holding,
            At::Out => {
                return None;
            },
            other => {
                self.board.place(k, other, Tracked(po));
                return None;
            },
        };
        let by_itself = self.sleeping;
        if by_itself {
            self.sleeping = false;
            self.board.running_add();
        }
        self.woken = false;
        self.board.place(k, to, Tracked(po));
        Some(by_itself || !self.inbox.is_empty() || stopping)
    }

    /// 眠った形にあるか。判定の`Wait`とメインのworkerの待ちは、これが偽になるまで欄の条件変数で待つ。
    pub fn asleep(&self) -> bool {
        self.sleeping
    }

    /// メインのworkerが、`Park`が戻った後か`Pending::run`を呼んだ後に、眠りが終わったかを読む。何かが起こしたか、受け箱
    /// に知らせがあるか、`ready` (ループにすることがあるか止まりの途中) なら、眠った形にまだあれば形を終えて`running`に
    /// 数え、`woken`を下ろし、`Some(true)`である。仮想の時計では次に時計の門を通る。`Some(false)`は眠りのままで、
    /// `None`は誤用である。
    pub fn rise(&mut self, ready: bool) -> Option<bool>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        if k == 0 || k != self.board.main() {
            return None;
        }
        let asleep = self.sleeping;
        if asleep && !self.woken && self.inbox.is_empty() && !ready {
            return Some(false);
        }
        let (v, Tracked(po)) = self.board.pick(k);
        match v {
            At::Slept => {},
            At::Out => {
                return None;
            },
            other => {
                self.board.place(k, other, Tracked(po));
                return None;
            },
        }
        if asleep {
            self.sleeping = false;
            self.board.running_add();
        }
        self.woken = false;
        let to = if self.board.virt() {
            At::Risen
        } else {
            At::Work
        };
        self.board.place(k, to, Tracked(po));
        Some(true)
    }

    /// 時計の門。worker 0の欄で、眠りを終えたworker `k`は、worker 0が時計を持たない間だけ進む。
    pub fn pass(&mut self, k: usize) -> Gate
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 || k == 0 {
            return Gate::Misuse;
        }
        let (v, Tracked(po)) = self.board.pick(k);
        match v {
            At::Risen => {},
            At::Out => {
                return Gate::Misuse;
            },
            other => {
                self.board.place(k, other, Tracked(po));
                return Gate::Misuse;
            },
        }
        if self.advancing {
            self.board.place(k, At::Risen, Tracked(po));
            return Gate::Held;
        }
        self.board.place(k, At::Work, Tracked(po));
        Gate::Passed
    }

    /// 判定の`Own`の1つ目の呼び出し。worker 0の欄で、`running`、`owed`、`holds`をこの順に読み、次に欄の受け箱と
    /// `woken`を読む。`None`は誤用である。
    pub fn own_counts(&mut self) -> Option<Own>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let (v, Tracked(po)) = self.board.pick(0);
        match v {
            At::Judging => {},
            At::Out => {
                return None;
            },
            other => {
                self.board.place(0, other, Tracked(po));
                return None;
            },
        }
        let running = self.board.running_load();
        let owed = self.board.owed_load();
        let holds = self.board.holds_load();
        let own = Own {
            inbox: !self.inbox.is_empty(),
            woken: self.woken,
            others_running: running != 0,
            owed: owed != 0,
            holds,
        };
        let quiet = !(own.inbox || own.woken || own.others_running || own.owed);
        self.board.place(0, At::Owned { quiet }, Tracked(po));
        Some(own)
    }

    /// 判定の`Own`の2つ目の呼び出し。同じ区間で、シェルが読んだmail、`NOTICE`、止まりを受け取り、`Own`の事実を決める。
    /// 答えはすべての事実が静かかで、`None`は誤用である。
    pub fn own_facts(&mut self, mail: bool, notice: bool, stop: bool) -> Option<bool>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let (v, Tracked(po)) = self.board.pick(0);
        let counted = match v {
            At::Owned { quiet } => quiet,
            At::Out => {
                return None;
            },
            other => {
                self.board.place(0, other, Tracked(po));
                return None;
            },
        };
        let quiet = counted && !mail && !notice && !stop;
        self.board.place(0, At::Owned { quiet }, Tracked(po));
        Some(quiet)
    }

    /// `Advance`の止め。worker 0の欄で`running`を読み、どのworkerも数えられていなければ`advancing`を立てる。
    /// `Some(false)`: どれかのworkerが数えられている。`None`は誤用で、本物の時計のrunでもそうである。
    pub fn hold(&mut self) -> Option<bool>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 || !self.board.virt() {
            return None;
        }
        let (v, Tracked(po)) = self.board.pick(0);
        match v {
            At::Owned { .. } => {},
            At::Out => {
                return None;
            },
            other => {
                self.board.place(0, other, Tracked(po));
                return None;
            },
        }
        if self.board.running_load() != 0 {
            self.board.place(0, v, Tracked(po));
            return Some(false);
        }
        self.advancing = true;
        self.board.place(0, At::Holding, Tracked(po));
        Some(true)
    }

    /// `hold`の止めを終え、`advancing`を下ろす。真なら、シェルはこの欄の条件変数で門を待つworkerを鳴らす。止めて
    /// いなければ何もしない。
    pub fn free(&mut self) -> bool
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return false;
        }
        let (v, Tracked(po)) = self.board.pick(0);
        match v {
            At::Holding => {},
            At::Out => {
                return false;
            },
            other => {
                self.board.place(0, other, Tracked(po));
                return false;
            },
        }
        self.advancing = false;
        self.board.place(0, At::Owned { quiet: true }, Tracked(po));
        true
    }

    /// 判定がループに戻る (`Restart`と`RootClosed`)。worker 0がまだ眠った形なら形を終えて`running`に数え、`woken`を
    /// 下ろす。偽は誤用である。
    pub fn restart(&mut self) -> bool
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return false;
        }
        let (v, Tracked(po)) = self.board.pick(0);
        match v {
            At::Judging | At::Owned { .. } => {},
            At::Out => {
                return false;
            },
            other => {
                self.board.place(0, other, Tracked(po));
                return false;
            },
        }
        if self.sleeping {
            self.sleeping = false;
            self.board.running_add();
        }
        self.woken = false;
        self.board.place(0, At::Work, Tracked(po));
        true
    }

    /// `holds`を下ろす。立っていたなら、同じ区間でworker 0を起こす。worker 0の欄で呼び、`None`は誤用である。
    /// `Some((before, ring))`の`before`は前の値である。
    pub fn lower_holds(&mut self) -> Option<(bool, Ring)>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let before = self.board.holds_swap(false);
        if before {
            Some((true, self.rouse()))
        } else {
            Some((false, Ring::Quiet))
        }
    }

    /// worker `k`がループを出る前に、worker 0の欄でworker 0を起こす。`None`は誤用である。
    pub fn bye(&mut self, k: usize) -> Option<Ring>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 || k == 0 {
            return None;
        }
        let (v, Tracked(po)) = self.board.pick(k);
        match v {
            At::Out => {
                return None;
            },
            At::Leaving | At::Left => {
                self.board.place(k, v, Tracked(po));
                return None;
            },
            _ => {},
        }
        let ring = self.rouse();
        self.board.place(k, At::Leaving, Tracked(po));
        Some(ring)
    }

    /// ループを出たworkerを、自分の欄で`running`から抜く。眠った形なら、もう数えられていないので形を終えるだけである。
    /// worker 0のほかのworkerは先に`bye`をしている。worker 0は`advancing`も下ろす。偽は誤用である。
    pub fn leave(&mut self) -> bool
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        let (v, Tracked(po)) = self.board.pick(k);
        match v {
            At::Out => {
                return false;
            },
            At::Leaving => {},
            At::Left => {
                self.board.place(k, v, Tracked(po));
                return false;
            },
            other => {
                if k != 0 {
                    self.board.place(k, other, Tracked(po));
                    return false;
                }
            },
        }
        self.advancing = false;
        if self.sleeping {
            self.sleeping = false;
        } else {
            self.board.running_sub();
        }
        self.board.place(k, At::Left, Tracked(po));
        true
    }

    /// worker `k`の`Wake`。このworkerは`k`が眠りの集合から取り出したもので、ここで起こす。`None`は誤用である。
    pub fn carry_wake(&mut self, k: usize) -> Option<Ring>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let (v, Tracked(po)) = self.board.pick(k);
        match v {
            At::Carry { t } => {
                if t != self.k {
                    self.board.place(k, v, Tracked(po));
                    return None;
                }
            },
            At::Out => {
                return None;
            },
            other => {
                self.board.place(k, other, Tracked(po));
                return None;
            },
        }
        let ring = self.rouse();
        self.board.place(k, At::Work, Tracked(po));
        Some(ring)
    }
}

} // verus!
