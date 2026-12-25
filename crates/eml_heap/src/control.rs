//! 実行の制御。セッションに1つあり、CLIと、どのworkerのヒープも`Arc`で同じものを見る。実行を止める理由の語と、
//! セッションのヒープがOSから取ったページのバイト数と、上限を持つ (docs/spec/object-model.mdの「実行の制御」)。
//! 検査モードの論理的なworker IDの表 (`Owners`) は`Control`でなく、その表で数えるヒープのものである
//! (docs/spec/object-model.mdの「論理的なworker ID」)。

use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicI64, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vstd::prelude::*;
use vstd::raw_ptr::Dealloc;

use crate::alloc::PageHeader;
#[cfg(verus_only)]
use crate::alloc::page_base;
use crate::error::HeapError;
use crate::heap::Heap;
use crate::mode::Mode;

verus! {

/// 実行の上限。`Control` を作るときに決め、変えない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// セッションのヒープが OS から取るページのバイト数の上限。
    pub max_bytes: usize,
    /// `evv` の長さの上限。
    pub max_evv: usize,
    /// `main`とタスクを走らせるworkerの数。`Control`はworkerごとに止める語を1つ持ち、メインのworkerの語をもう1つ持つ。
    /// runが受け付けるのは1以上`MAX_WORKERS`以下である。
    pub workers: usize,
}

/// 1つのrunのworkerの数の上限。共有のrcの境目の幅は、1つの数を同時に動かすスレッドが`MAX_WORKERS + 1`個までなら足りる
/// (`rc.rs`のconstのassert、docs/spec/object-model.mdの「上限」)。runの数をここで抑えるのは`sequence::run`である。
pub const MAX_WORKERS: usize = 1024;

impl Default for Limits {
    fn default() -> Limits {
        Limits { max_bytes: usize::MAX, max_evv: usize::MAX, workers: 1 }
    }
}

/// 実行を止めた理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Interrupted,
    Terminated,
    DepthLimit,
    MemoryLimit,
    Ended,
    /// worker が次の安全点で知らせを集めること。止めずに続けるので、利用者には見せない。
    Notice,
}

pub struct Control {
    stop: AtomicU32,
    /// workerごとの止める語。添字がworkerの番号である。`Control::new`で`limits.workers + 1`個作り、増やしも減らしも
    /// しない。最後の語 (添字`limits.workers`) は、メインのworkerを別に持つrunではそのworkerが使い、持たないrunでは
    /// 使わない。各workerの`Ctx`が自分の語の`Arc`を写して持つ。
    words: Vec<Arc<AtomicU32>>,
    end: AtomicU32,
    code: AtomicI64,
    bytes: AtomicUsize,
    signals: AtomicU32,
    watched: AtomicU32,
    limits: Limits,
    pages: PageMap,
    /// ページの表の登録の証が、どの `Control` のものかを見分ける番号。
    // 仕様だけが読む
    #[cfg_attr(not(verus_keep_ghost), allow(dead_code))]
    id: u64,
}

/// 検査モードの論理的なworker IDの表 (docs/spec/object-model.mdの「論理的なworker ID」)。表で数えるヒープとそのハンドル
/// (`Owners`) のもので、どのコードも表を空にしない。
// 中身はVerusに見せない (信頼の一覧のT15)。数は証明の対象にせず、`Owners::check`が数え直して確かめる
#[verifier::external_body]
pub(crate) struct WorkerIds {
    /// まだ出していない最小の ID。0 は基の ID なので 1 から始める。
    next: AtomicU32,
    /// 退いて使い回せる ID。最後に退いたものが末尾にある。
    free: Mutex<Vec<u32>>,
    /// ID ごとの、rc が正の生きている物体の数。`CHUNK_IDS` 個ずつの塊に分け、塊を `Arc` で各ヒープの写しと分け合う。
    chunks: Mutex<Vec<Arc<Chunk>>>,
}

/// 検査モードのページの表 (docs/spec/object-model.mdの「ページの表」)。同じ`Control`のヒープが取ったページを、
/// 凍結した塊のページも含めて登録する。項目はページの確保のポインタで、空ならnullである。検査モードの操作は、即値で
/// ない語をたどる前にそのページが登録されているかを確かめる。番地からブロックを引くときは、項目のポインタから
/// ブロックのポインタを作る。速いモードは触れない。
// 64 KiBのページの番号 (番地 >> 16) を、6ビットずつの上の3段と下位14ビットの葉で、4段に引く基数の表である。
// 中身はVerusに見せない (信頼の一覧のT15)
#[verifier::external_body]
pub(crate) struct PageMap {
    top: OnceLock<Box<Node<Node<Node<Leaf>>>>>,
}

/// `control` の表に番地 `page` のページを登録した証。登録したヒープの確保器がページごとに1つ持ち、ページを返す前に
/// `unregister_page` に渡して手放す。作れるのは `register_page` だけである (信頼の一覧の T15)。ページを返すための
/// `Dealloc` を中に持つので、確保したページ1つにつき証は高々1つである。
#[cfg_attr(not(verus_keep_ghost), allow(dead_code))]
pub(crate) tracked struct Registered {
    ghost page: usize,
    ghost control: u64,
    tracked dealloc: Dealloc,
}

impl Registered {
    /// 登録したページの番地。
    pub(crate) closed spec fn page(&self) -> usize {
        self.page
    }

    /// 登録した `Control` の番号 (`Control::ident`)。
    pub(crate) closed spec fn control(&self) -> u64 {
        self.control
    }

    /// 登録したページを返すための `Dealloc`。
    pub(crate) closed spec fn dealloc(&self) -> Dealloc {
        self.dealloc
    }
}

/// 番地 `a` のブロックのページが、`control` のページの表に登録されているか (T15)。表だけを読み、`a` の指すメモリには
/// 触れない。約束は1つで、`a` のページを `control` に登録した証 `t` を渡せば真を返す。証があるうちは、そのページを
/// 外すのは証を手放す `unregister_page` だけで、ページは確保したままなので同じ番地をほかの登録が使うこともない。
#[verifier::external_body]
#[inline]
pub(crate) fn page_known(
    control: &Control,
    a: usize,
    Tracked(t): Tracked<Option<&Registered>>,
) -> (r: bool)
    ensures
        t matches Some(t) && t.page() == page_base(a) && t.control() == control.ident() ==> r,
{
    control.pages.contains(a)
}

/// ページ`page`を`control`のページの表に登録し、そのページの`Dealloc`を入れた証を返す。ページを確保した
/// 直後に呼ぶ。`Dealloc`は確保したページに1つしかないので、証が2つできることはない。
pub(crate) fn register_page(control: &Control, page: *mut u8, Tracked(d): Tracked<Dealloc>) -> (t:
    Tracked<Registered>)
    requires
        d.addr() == page@.addr,
    ensures
        t@.page() == page@.addr,
        t@.control() == control.ident(),
        t@.dealloc() == d,
{
    map_insert(control, page);
    Tracked(Registered { page: page@.addr, control: control.ident(), dealloc: d })
}

/// 番地 `page` のページを `control` のページの表から外し、証を手放して中の `Dealloc` を返す。ページを返す前に呼ぶ。
pub(crate) fn unregister_page(
    control: &Control,
    page: usize,
    Tracked(t): Tracked<Registered>,
) -> (d: Tracked<Dealloc>)
    requires
        t.page() == page,
        t.control() == control.ident(),
    ensures
        d@ == t.dealloc(),
{
    map_remove(control, page);
    let tracked Registered { dealloc, .. } = t;
    Tracked(dealloc)
}

/// 表の項目にページの確保のポインタを置く (T15)。呼ぶのは`register_page`だけである。
#[verifier::external_body]
fn map_insert(control: &Control, page: *mut u8) {
    control.pages.insert(page.cast());
}

/// 番地`a`のページが`control`の表にあれば、登録したときのページのポインタを返す (T15)。表だけを読み、`a`の
/// 指すメモリには触れない。返すポインタは確保のポインタそのものなので、provenanceはページの確保のものである。
#[verifier::external_body]
#[inline]
pub(crate) fn page_at(control: &Control, a: usize) -> (r: Option<*mut PageHeader>)
    ensures
        r matches Some(p) ==> p@.addr == page_base(a),
{
    control.pages.get(a)
}

/// 表からページの項目を空ける (T15)。呼ぶのは`unregister_page`だけである。
#[verifier::external_body]
fn map_remove(control: &Control, page: usize) {
    control.pages.remove(page);
}

/// 新しい `Control` の番号。プロセスの中で同じ番号を2度出さない (T15)。
#[verifier::external_body]
fn fresh_control_id() -> u64 {
    CONTROL_IDS.fetch_add(1, Ordering::Relaxed)
}

/// ヒープが持つ、`WorkerIds` の数の塊の写し (docs/spec/object-model.md の「論理的な worker ID」)。数を変えるたびに
/// 表の lock を取らないように、塊の `Arc` を写して持ち、写しにない ID が来たときだけ写し直す。速いモードのヒープは
/// 何も持たない写しのまま触れない。
#[verifier::external_body]
pub(crate) struct IdCounts {
    table: Option<Arc<WorkerIds>>,
    chunks: Vec<Arc<Chunk>>,
}

/// 検査モードの所有者の表のハンドル (docs/spec/object-model.mdの「論理的なworker ID」)。1つのrunかセッションの
/// ヒープは1つのハンドルで作る。表は、ヒープかハンドルが持つかぎり生きる。速いモードのヒープのハンドルは表を持たない。
// 中身はVerusに見せない (信頼の一覧のT15)
#[verifier::external_body]
pub struct Owners {
    table: Option<Arc<WorkerIds>>,
}

impl PageMap {
    #[verifier::external_body]
    pub(crate) fn empty_map() -> PageMap {
        PageMap { top: OnceLock::new() }
    }
}

// どの関数も値について何も約束しない (T15)。`fork_id` と `retire_id` は前提が破れていれば状態を変えずに `None` を返し、
// 呼ぶ側が T5 の関数で止める
impl IdCounts {
    /// 何も持たない写し。速いモードのヒープと、`share` と `transfer_back` が写しをヒープから取り出している間の
    /// 置き場が使う。
    #[verifier::external_body]
    pub(crate) fn detached() -> IdCounts {
        IdCounts { table: None, chunks: Vec::new() }
    }

    /// 自分だけの新しい表の写し。基のID 0を使っているIDにする。
    #[verifier::external_body]
    pub(crate) fn alone() -> IdCounts {
        IdCounts::of(&Owners::new())
    }

    /// `owners`の表の写し。基のID 0を使っているIDにする。
    ///
    /// # Panics
    /// `owners`が表を持たないとき、つまり速いモードのヒープのハンドルのとき。
    #[verifier::external_body]
    pub(crate) fn of(owners: &Owners) -> IdCounts {
        let table = owners.table.as_ref().expect(
            "an owner handle of a fast heap for a checked heap",
        );
        let mut counts = IdCounts { table: Some(Arc::clone(table)), chunks: Vec::new() };
        counts.enter_id(0);
        counts
    }

    /// `id` を使っている ID にする。まだ出していない ID からも退いた ID からも外し、数の塊を `id` まで伸ばす。
    #[verifier::external_body]
    pub(crate) fn enter_id(&mut self, id: u32) {
        if let Some(ids) = &self.table {
            let mut free = lock(&ids.free);
            ids.next.fetch_max(id.saturating_add(1), Ordering::Relaxed);
            if let Some(i) = free.iter().position(|f| *f == id) {
                free.remove(i);
            }
            drop(free);
            self.chunks = ids.grow(id);
        }
    }

    /// `id` の数を1つ増やすか減らす。どのヒープも使っていない ID は数えない。壊れた前置きの所有者を読んでも大きな
    /// 表を確保せず、数え直しがその ID の `OwnedMiscount` を返すためである。
    // 数は証明の対象にしないので、桁あふれで panic する道を作らないように wrapping で数える (`fetch_add` は回る)
    #[verifier::external_body]
    pub(crate) fn count_id(&mut self, id: u32, up: bool) {
        let (c, i) = (id as usize / CHUNK_IDS, id as usize % CHUNK_IDS);
        if c >= self.chunks.len() {
            match &self.table {
                Some(ids) => self.chunks = lock(&ids.chunks).clone(),
                None => return,
            }
            if c >= self.chunks.len() {
                return;
            }
        }
        let n = &self.chunks[c][i];
        if up {
            n.fetch_add(1, Ordering::Relaxed);
        } else {
            n.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// 最後に退いた ID か、なければまだ出していない最小の ID を出す。ID が `u32` の上限に届いていれば `None` を返す。
    #[verifier::external_body]
    pub(crate) fn fork_id(&mut self) -> Option<u32> {
        let ids = self.table.as_ref()?;
        let mut free = lock(&ids.free);
        let id = match free.pop() {
            Some(id) => id,
            None => {
                let id = ids.next.load(Ordering::Relaxed);
                if id == u32::MAX {
                    return None;
                }
                ids.next.store(id + 1, Ordering::Relaxed);
                id
            },
        };
        drop(free);
        self.chunks = ids.grow(id);
        Some(id)
    }

    /// `id` を退かせる。`id` が 0 か、出していないか、もう退いていれば `None` を返す。そうでなければ `id` の数を返し、
    /// 数が 0 のときだけ `id` を使い回せるようにする。
    ///
    /// 呼ぶ前に、ID を出してから `id` の数を変えたどのスレッドの書き込みも、この呼び出しより前に起きていること
    /// (happens-before) を、呼ぶ側が保つ。数は Relaxed で数えるので、この表は順序を作らない。`par` では、子が結果を
    /// Release で公開し、親が Acquire で読んでから `transfer_back` とこの呼び出しをする
    /// (docs/spec/object-model.md の「論理的な worker ID」)。
    #[verifier::external_body]
    pub(crate) fn retire_id(&self, id: u32) -> Option<u64> {
        let ids = self.table.as_ref()?;
        let mut free = lock(&ids.free);
        if id == 0 || id >= ids.next.load(Ordering::Relaxed) || free.contains(&id) {
            return None;
        }
        let live = ids.live(id);
        if live == 0 {
            free.push(id);
        }
        Some(live)
    }
}

/// 0 の止める語を `n` 個作る。
fn stop_words(n: usize) -> (r: Vec<Arc<AtomicU32>>)
    ensures
        r.len() == n,
{
    let mut words = Vec::new();
    let mut i = 0;
    while i < n
        invariant
            words.len() == i,
            i <= n,
        decreases n - i,
    {
        words.push(Arc::new(AtomicU32::new(0)));
        i += 1;
    }
    words
}

impl Control {
    /// `limits.workers + 1`個の止める語を持つ`Control`。runには`main`を走らせるworkerが要るので`limits.workers`は1以上
    /// で、`+ 1`が溢れないように`usize::MAX`未満である。この範囲は前提で、実行時には確かめない。
    pub fn new(limits: Limits) -> (r: Control)
        requires
            1 <= limits.workers < usize::MAX,
        ensures
            r.word_count() == limits.workers + 1,
    {
        Control {
            stop: AtomicU32::new(0),
            words: stop_words(limits.workers + 1),
            end: AtomicU32::new(0),
            code: AtomicI64::new(0),
            bytes: AtomicUsize::new(0),
            signals: AtomicU32::new(0),
            watched: AtomicU32::new(0),
            limits,
            pages: PageMap::empty_map(),
            id: fresh_control_id(),
        }
    }

    /// 止める語の数。`limits.workers + 1`である。
    pub closed spec fn word_count(&self) -> nat {
        self.words@.len()
    }

    /// この `Control` の番号。
    pub(crate) closed spec fn ident(&self) -> u64 {
        self.id
    }

    /// 上限のない新しい `Control`。
    // `Heap::new` はモードごとに呼ぶ側の crate で写される。`Arc` を作る処理をその写しに含めると、計測のプログラムの
    // コード生成単位の分け方が変わり、速い道が呼ぶ側に展開されなくなったので、モードによらないこの関数に置く
    // (docs/implementation/benchmarks.md の「`eml_heap` のインライン化」)
    pub(crate) fn unbounded() -> Arc<Control> {
        // `Limits::default()` と同じ値を書く。`Default` の実装は値を約束しないので、`new` の前提を示せないためである
        Arc::new(Control::new(Limits { max_bytes: usize::MAX, max_evv: usize::MAX, workers: 1 }))
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// worker `k` の止める語。`Ctx` が写して持ち、安全点で読む。
    ///
    /// # Panics
    /// `k`が`limits.workers`より大きいとき。
    pub fn word(&self, k: usize) -> Arc<AtomicU32>
        requires
            k < self.word_count(),
    {
        self.words[k].clone()
    }
}

} // verus!
// 実行系は、安全点で止めたときにこの文言を出す
impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Stop::Interrupted => "interrupted",
            Stop::Terminated => "terminated",
            Stop::DepthLimit => "the call depth limit is exceeded",
            Stop::MemoryLimit => "the memory limit is exceeded",
            Stop::Ended => "the run has ended",
            Stop::Notice => "a signal notice",
        })
    }
}

// 止める語が伝えるのは「止めよ」のビットだけで、確保量の数が伝えるのもその値だけである。シグナルの語と見張りの語も
// ビットだけを伝える。どれにも、ほかのメモリへの書き込みを公開する役はない。そのため、どの読み書きもRelaxedで足りる
impl Control {
    pub const INTERRUPT: u32 = 1;
    pub const MEMORY: u32 = 2;
    /// worker の止める語にだけ立つ。run が終わったので、worker はエントリへ戻れ、という意味である。`stop` には立てない
    /// (host の読み手が見る語を変えないため)。
    pub const END: u32 = 4;
    pub const TERMINATE: u32 = 8;
    /// worker の止める語にだけ立つ。次の安全点で知らせを集めよ、という意味である。
    pub const NOTICE: u32 = 1 << 30;
    /// シグナルの語で、中継済みのビットを保留のビットから離す幅。
    const RELAYED_SHIFT: u32 = 16;
    const PENDING_MASK: u32 = (1 << Self::RELAYED_SHIFT) - 1;

    /// 止めるビットを `stop` とすべての worker の語に直接書く。語へ写す仲介を置かず、止まる時点を書いた時点で決める。
    /// シグナルの handler からも呼ぶので、確保も lock もしない。
    fn raise(&self, bits: u32) {
        self.stop.fetch_or(bits, Ordering::Relaxed);
        self.raise_words(bits);
    }

    fn raise_words(&self, bits: u32) {
        for word in &self.words {
            word.fetch_or(bits, Ordering::Relaxed);
        }
    }

    fn lower_words(&self, bits: u32) {
        for word in &self.words {
            word.fetch_and(!bits, Ordering::Relaxed);
        }
    }

    pub fn interrupt(&self) {
        self.raise(Self::INTERRUPT);
    }

    pub fn terminate(&self) {
        self.raise(Self::TERMINATE);
    }

    /// runの終わりをすべてのworkerに知らせる。`stop`にも終わりの欄にも書かない。呼ぶのはrun自身の手順だけである。
    /// runを外から止めるには`interrupt`か`terminate`を使う。外から立てたENDは、どのworkerもコードの中でそれに当たら
    /// なければ、runを内部の誤りで終わらせる (docs/spec/scheduler.mdの「runの終わり」)。
    pub fn end_run(&self) {
        self.raise_words(Self::END);
    }

    /// すべての worker の語から `END` を下ろす。
    pub fn clear_end(&self) {
        self.lower_words(Self::END);
    }

    /// worker `k` に、次の安全点で知らせを集めるよう求める。
    pub fn notice(&self, k: usize) {
        self.words[k].fetch_or(Self::NOTICE, Ordering::Relaxed);
    }

    /// worker `k` が知らせを集めるときに `NOTICE` を下ろす。
    pub fn take_notice(&self, k: usize) {
        self.words[k].fetch_and(!Self::NOTICE, Ordering::Relaxed);
    }

    /// シグナル `bits` (`INTERRUPT` か `TERMINATE`) を、待つタスクへ届けるまで保留にする。
    pub fn defer(&self, bits: u32) {
        self.signals.fetch_or(bits, Ordering::Relaxed);
    }

    /// まだ届けていない (保留の) シグナルのビット。中継済みのものも含む。
    pub fn pending_signals(&self) -> u32 {
        self.signals.load(Ordering::Relaxed) & Self::PENDING_MASK
    }

    /// 保留のうちまだ中継していないビットを中継済みにして返す。1回の保留につき、返すのは1回だけである。
    pub fn claim_signals(&self) -> u32 {
        let mut new = 0;
        let _ = self
            .signals
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |s| {
                new = s & Self::PENDING_MASK & !(s >> Self::RELAYED_SHIFT);
                (new != 0).then_some(s | new << Self::RELAYED_SHIFT)
            });
        new
    }

    /// 届けたシグナル `bits` の保留と中継済みを下ろす。
    pub fn settle(&self, bits: u32) {
        self.signals
            .fetch_and(!(bits | bits << Self::RELAYED_SHIFT), Ordering::Relaxed);
    }

    /// シグナルの語を空にし、保留だったビットを返す。
    pub fn take_pending(&self) -> u32 {
        self.signals.swap(0, Ordering::Relaxed) & Self::PENDING_MASK
    }

    /// 待つタスクのいるシグナルのビットを書く。handler はこれを読んで、止めるか保留にするかを決める。
    pub fn set_watched(&self, bits: u32) {
        self.watched.store(bits, Ordering::Relaxed);
    }

    pub fn watched(&self) -> u32 {
        self.watched.load(Ordering::Relaxed)
    }

    /// worker `k` の止める語の値。`Ctx::poll` は写した自分の語を直接読むので、これを通らない。
    pub fn worker_bits(&self, k: usize) -> u32 {
        self.words[k].load(Ordering::Relaxed)
    }

    /// `exit n` の終わりを書く。最初の書き手だけが `code` を書いて真を返し、後の書き手は何も変えずに偽を返す。
    pub fn exit(&self, code: i64) -> bool {
        if self
            .end
            .compare_exchange(0, 1, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }
        self.code.store(code, Ordering::Relaxed);
        true
    }

    /// 終わりが書かれていれば、その終了コード。worker が戻った後で host が読む。
    pub fn exit_code(&self) -> Option<i64> {
        match self.end.load(Ordering::Relaxed) {
            0 => None,
            _ => Some(self.code.load(Ordering::Relaxed)),
        }
    }

    /// runの始めに終わりの欄を開き、すべてのworkerの語から`NOTICE`と`END`を下ろす。止めるビットと
    /// シグナルの語は下ろさない。
    pub fn begin_run(&self) {
        self.end.store(0, Ordering::Relaxed);
        self.lower_words(Self::NOTICE | Self::END);
    }

    /// 止める理由のビットと、すべてのworkerの語と、シグナルの語と見張りの語をすべて下ろし、終わりの欄を開く。確保量が
    /// 上限を下回ってもビットは下りないので、止めるビットを下ろすのはこの関数だけである。`NOTICE`は
    /// `take_notice`と`begin_run`も下ろし、`END`は`clear_end`と`begin_run`も下ろす。
    pub fn clear(&self) {
        self.stop.store(0, Ordering::Relaxed);
        for word in &self.words {
            word.store(0, Ordering::Relaxed);
        }
        self.end.store(0, Ordering::Relaxed);
        self.signals.store(0, Ordering::Relaxed);
        self.watched.store(0, Ordering::Relaxed);
    }

    // `Ctx::poll`は安全点ごとにこれを読む。総称でない関数は、`#[inline]`がないとほかのcrateから
    // 展開できない
    #[inline]
    pub fn stop_bits(&self) -> u32 {
        self.stop.load(Ordering::Relaxed)
    }

    /// セッションのヒープが OS から取ったページのバイト数。
    pub fn bytes(&self) -> usize {
        self.bytes.load(Ordering::Relaxed)
    }

    /// ページを取った分を確保量に足す。確保量が上限を超えたら`MEMORY`を立てる
    /// (docs/spec/object-model.md の「実行の制御」)。
    pub(crate) fn charge(&self, bytes: usize) {
        let total = self
            .bytes
            .fetch_add(bytes, Ordering::Relaxed)
            .saturating_add(bytes);
        if total > self.limits.max_bytes {
            self.raise(Self::MEMORY);
        }
    }

    /// 今の確保量に `bytes` を足すと上限を超えるか。確保より前に大きさが分かるとき、確保を試す前に止めるのに使う。
    pub(crate) fn over_budget(&self, bytes: usize) -> bool {
        self.bytes().saturating_add(bytes) > self.limits.max_bytes
    }

    pub(crate) fn refund(&self, bytes: usize) {
        self.bytes.fetch_sub(bytes, Ordering::Relaxed);
    }
}

/// 数の塊1つが受け持つ ID の数。
// Miri では、塊の大きさに比例して数える費用が増える。1024 個にすると、検査モードの `trusted` のテスト1本が
// Tree Borrows で2倍の時間になったので、小さく保つ
const CHUNK_IDS: usize = 64;

type Chunk = [AtomicU64; CHUNK_IDS];

/// 次に作る `Control` の番号。
static CONTROL_IDS: AtomicU64 = AtomicU64::new(0);

/// ページの表の上の3段の、1つの表の項目の数。
const MAP_FAN: usize = 64;
/// ページの表の葉の項目の数。1つの葉が2^14個のページ (1 GiB) を受け持つ。
// Miriでは、表を作る費用が表の大きさによらないように、どの表も繰り返しの式で作る。段の表を落とすときは項目を1つ
// ずつ落とすので、段の項目の数は小さく保つ。葉の項目は落とすものを持たない
const LEAF_PAGES: usize = 1 << 14;

type Leaf = [AtomicPtr<PageHeader>; LEAF_PAGES];
type Node<T> = [OnceLock<Box<T>>; MAP_FAN];

/// ページの番号を、3つの段の添字と葉の添字に分ける。番号が表の外 (番地が2^48以上) なら`None`。
fn map_slot(a: usize) -> Option<([usize; 3], usize)> {
    let n = a >> 16;
    (n >> 32 == 0).then(|| {
        let step = |k: u32| (n >> (14 + 6 * k)) % MAP_FAN;
        ([step(2), step(1), step(0)], n % LEAF_PAGES)
    })
}

/// 項目がみな空の表。
fn empty_node<T>() -> Box<Node<T>> {
    Box::new([const { OnceLock::new() }; MAP_FAN])
}

/// 番地 `a` のページが表にあるか。値の約束を持たない読みで、T14 の `foreign_header` と `foreign_children`、T15 の
/// `region_known` が使う。
pub(crate) fn control_knows(control: &Control, a: usize) -> bool {
    control.pages.contains(a)
}

/// `Heap` を落とすときに、確保器の `Drop` がページを返す前に表から外す。登録の証は確保器とともに消える。
pub(crate) fn forget_page(control: &Control, page: usize) {
    control.pages.remove(page);
}

// 項目は、ページの物体の語をほかのスレッドへ渡す前に置き、ページを返す前に空ける。語を受けたスレッドは、語の
// 受け渡しのhappens-beforeの辺で項目を見るので、表の読み書きはRelaxedで足りる。ページの頭の読む欄は登録の後に
// 書くが、語を渡す前に書き終えるので、同じ辺で見える (docs/spec/object-model.mdの「検査モードの約束」)
impl PageMap {
    fn entry(&self, a: usize) -> Option<&AtomicPtr<PageHeader>> {
        let ([i, j, k], at) = map_slot(a)?;
        let leaf = self.top.get()?[i].get()?[j].get()?[k].get()?;
        Some(&leaf[at])
    }

    fn get(&self, a: usize) -> Option<*mut PageHeader> {
        let page = self.entry(a)?.load(Ordering::Relaxed);
        (!page.is_null()).then_some(page)
    }

    fn contains(&self, a: usize) -> bool {
        self.get(a).is_some()
    }

    fn insert(&self, page: *mut PageHeader) {
        let ([i, j, k], at) =
            map_slot(page.addr()).expect("a page below 2^48 for the checked-mode page map");
        let leaf = self.top.get_or_init(empty_node)[i].get_or_init(empty_node)[j]
            .get_or_init(empty_node)[k]
            .get_or_init(|| Box::new([const { AtomicPtr::new(std::ptr::null_mut()) }; LEAF_PAGES]));
        leaf[at].store(page, Ordering::Relaxed);
    }

    fn remove(&self, a: usize) {
        if let Some(entry) = self.entry(a) {
            entry.store(std::ptr::null_mut(), Ordering::Relaxed);
        }
    }
}

// 表の lock の中では panic しないので、毒の入った lock も中身はそのまま使える
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl WorkerIds {
    fn empty_table() -> WorkerIds {
        WorkerIds {
            next: AtomicU32::new(1),
            free: Mutex::new(Vec::new()),
            chunks: Mutex::new(Vec::new()),
        }
    }

    /// 数の塊を `id` まで伸ばし、塊の一覧の写しを返す。
    fn grow(&self, id: u32) -> Vec<Arc<Chunk>> {
        let mut chunks = lock(&self.chunks);
        while chunks.len() <= id as usize / CHUNK_IDS {
            chunks.push(Arc::new(std::array::from_fn(|_| AtomicU64::new(0))));
        }
        chunks.clone()
    }

    fn live(&self, id: u32) -> u64 {
        lock(&self.chunks)
            .get(id as usize / CHUNK_IDS)
            .map_or(0, |chunk| {
                chunk[id as usize % CHUNK_IDS].load(Ordering::Relaxed)
            })
    }
}

impl IdCounts {
    /// ID `id` の、rc が正の生きている物体の数。
    pub(crate) fn owned_by(&self, id: u32) -> u64 {
        self.table.as_ref().map_or(0, |ids| ids.live(id))
    }

    /// この写しの表のハンドル。
    pub(crate) fn owners(&self) -> Owners {
        Owners {
            table: self.table.clone(),
        }
    }
}

impl Clone for Owners {
    fn clone(&self) -> Owners {
        Owners {
            table: self.table.clone(),
        }
    }
}

impl Default for Owners {
    fn default() -> Owners {
        Owners::new()
    }
}

impl Owners {
    /// 新しい空の表のハンドル。
    pub fn new() -> Owners {
        Owners {
            table: Some(Arc::new(WorkerIds::empty_table())),
        }
    }

    /// IDごとの数を、`heaps`のページのrcが正の生きている物体の所有者から数え直して確かめる。食い違うIDのうち最小の
    /// ものを`OwnedMiscount`で返す。速いモードでは何もしない (docs/spec/object-model.mdの「論理的なworker ID」)。
    ///
    /// 数え直す前に、この表のすべてのヒープを渡し、どのヒープもほかのスレッドからの解放を取り込み終えていて、
    /// 呼んでいる間どのスレッドもヒープに触れないこと。この関数は取り込めないので、検査モードでは、受けて取り込んで
    /// いない解放の残るヒープがあれば`NotQuiescent`を返す。
    ///
    /// # Panics
    /// ほかの表のヒープを渡したとき。検査モードで、このハンドルが表を持たないとき、つまり速いモードのヒープの
    /// ハンドルのとき。
    pub fn check<M: Mode>(&self, heaps: &[&Heap<M>]) -> Result<(), HeapError> {
        if !M::CHECKED {
            return Ok(());
        }
        let ids = self
            .table
            .as_ref()
            .expect("an owner check on the handle of a fast heap");
        assert!(
            heaps
                .iter()
                .all(|heap| heap.owners().table.is_some_and(|t| Arc::ptr_eq(&t, ids))),
            "an owner check over a heap of another table"
        );
        if heaps.iter().any(|heap| heap.remote_pending()) {
            return Err(HeapError::NotQuiescent);
        }
        let mut counted: BTreeMap<u32, u64> = BTreeMap::new();
        for heap in heaps {
            for owner in heap.owned_entries() {
                *counted.entry(owner).or_default() += 1;
            }
        }
        let chunks = lock(&ids.chunks);
        let table = chunks.len() * CHUNK_IDS;
        let in_table = (0..table).find(|&i| {
            chunks[i / CHUNK_IDS][i % CHUNK_IDS].load(Ordering::Relaxed)
                != counted.get(&(i as u32)).copied().unwrap_or(0)
        });
        let past_table = counted
            .keys()
            .map(|&id| id as usize)
            .find(|&id| id >= table);
        match in_table.into_iter().chain(past_table).min() {
            Some(worker) => Err(HeapError::OwnedMiscount {
                worker: worker as u32,
            }),
            None => Ok(()),
        }
    }
}

/// 止める理由。割り込み、終了の求め(`TERMINATE`)、確保量、runの終わり(`END`)、知らせの順に先に報告する。
/// ビットは呼ぶ側が速い道で読んだ値を受け、読み直さない。呼ぶ側はどれもビットが立っているときだけ呼ぶが、
/// 読み直すと、その間にほかのスレッドが`clear`して、どのビットも立っていない値を読みうるためである。
/// どのビットも立っていなければ`DepthLimit`を返すが、どの呼ぶ側もこの道を通らない。
#[cold]
pub(crate) fn stop_reason(bits: u32) -> Stop {
    if bits & Control::INTERRUPT != 0 {
        Stop::Interrupted
    } else if bits & Control::TERMINATE != 0 {
        Stop::Terminated
    } else if bits & Control::MEMORY != 0 {
        Stop::MemoryLimit
    } else if bits & Control::END != 0 {
        Stop::Ended
    } else if bits & Control::NOTICE != 0 {
        Stop::Notice
    } else {
        Stop::DepthLimit
    }
}
