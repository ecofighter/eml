//! スケジュールの方針と、どのインタプリタも知らせるフック (docs/spec/scheduler.mdの「フック」)。

use eml_steps::Label;

use std::num::NonZeroU32;

use crate::config::Sched;

/// workerの仕事の地点。`Policy::at`は、その地点を行う前にそれを見る。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Point {
    /// `eml_steps`のカーネルの手順か効果。それを行うインタプリタが知らせる。
    Kernel(Label),
    Shell(ShellPoint),
}

/// どのカーネルも決めない、シェルの地点。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellPoint {
    /// `wait_join`が最初の区間を取る前。
    JoinWait,
    /// workerが居残る前。`wait_join`では最初の区間が値も止まりも見なかった後、空きの手順では入口`Search`の
    /// `IncSearching`の後である (docs/spec/scheduler.mdの「眠りと起こし」、「`par`のforkとjoin」)。
    Linger,
    /// hostが操作を自分のdriverに出す前。
    Submit,
    /// hostが完了を持ち主に渡すために`cells`を呼ぶ前。
    HandBack,
    /// ループを出るworkerがすべての欄を終える (`Run::leave`) 前。
    Leave,
}

/// workerの方針。`pick`と`budget`の既定は`InOrder`のものである。`at`はスケジューラが読むものを何も決めない。スケジュー
/// ラは地点を行う前に、lockを持たずに`at`を呼び、何も読み返さない。テストは`at`の中で止まって、地点の順を決める。
pub trait Policy {
    /// 準備のできた列の今の通りに残る`len`個の項 (`len`は1以上) のうち、次に動かす項の位置。`len`以上の位置は内部の
    /// 誤りである。
    fn pick(&mut self, _len: usize) -> usize {
        0
    }

    /// タスクの項が開くときに引く、その項の操作の予算。`None`の予算は切れない。128以上の予算は、切れても`reorders`に数
    /// えない (docs/spec/scheduler.mdの「操作の予算」)。
    fn budget(&mut self) -> Option<NonZeroU32> {
        None
    }

    fn at(&self, _worker: u32, _point: Point) {}
}

/// `Sched::InOrder`の方針。列の頭を取り、予算は切れない。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InOrder;

impl Policy for InOrder {}

/// 予算の最大。`Seeded`は1からこの値までの予算を引く。
pub(crate) const FULL_BUDGET: u32 = 128;

/// `Sched::Seeded`の方針。worker `k`は、seedと`k`で決まる自分のsplitmix64の擬似乱数の列から、次の項と各項の予算を引く。
/// 項の中では何も切り替えない (docs/spec/scheduler.mdの「workerのループ」「操作の予算」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seeded {
    state: u64,
}

const SPLITMIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// 状態`state`のsplitmix64の次の値。
fn splitmix64(state: u64) -> u64 {
    let mut z = state.wrapping_add(SPLITMIX_GAMMA);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Seeded {
    /// seed `seed`のrunの、worker `k`の方針。その擬似乱数の列は`splitmix64(seed ^ k)`から始まる。
    pub fn new(seed: u64, k: u32) -> Seeded {
        Seeded {
            state: splitmix64(seed ^ u64::from(k)),
        }
    }

    fn next(&mut self) -> u64 {
        let z = splitmix64(self.state);
        self.state = self.state.wrapping_add(SPLITMIX_GAMMA);
        z
    }
}

impl Policy for Seeded {
    /// `len`は1以上である。スケジューラは0を渡さない。
    fn pick(&mut self, len: usize) -> usize {
        (self.next() % len as u64) as usize
    }

    fn budget(&mut self) -> Option<NonZeroU32> {
        Some(NonZeroU32::MIN.saturating_add((self.next() % u64::from(FULL_BUDGET)) as u32))
    }
}

/// `Sched`が選ぶ方針。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standard {
    InOrder(InOrder),
    Seeded(Seeded),
}

impl Standard {
    /// `sched`のrunの、worker `k`の方針。
    pub fn of(sched: Sched, k: u32) -> Standard {
        match sched {
            Sched::InOrder => Standard::InOrder(InOrder),
            Sched::Seeded(seed) => Standard::Seeded(Seeded::new(seed, k)),
        }
    }
}

impl Policy for Standard {
    fn pick(&mut self, len: usize) -> usize {
        match self {
            Standard::InOrder(policy) => policy.pick(len),
            Standard::Seeded(policy) => policy.pick(len),
        }
    }

    fn budget(&mut self) -> Option<NonZeroU32> {
        match self {
            Standard::InOrder(policy) => policy.budget(),
            Standard::Seeded(policy) => policy.budget(),
        }
    }
}
