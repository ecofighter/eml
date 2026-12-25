//! ヒープ: 確保、RC、解放の連鎖、フィールドの読み書き
//! (docs/spec/object-model.md の「核の操作」)。語を受ける操作と、ペイロードを
//! 呼ぶ側が書く `alloc` と `alloc_immortal` は `unsafe fn` で、安全の条件は docs/spec/object-model.md の「核の操作」にある。その条件の
//! 「生きている物体」は、`meta` に合うペイロード (走査する語、`scan` が 255 なら数の語、`BigInt` と `Float` なら値) を
//! すべて書いた物体を指す。データの生の語はこの条件に入らない。「付けた塊」は、ヒープに付けた凍結した塊とその祖先の塊である
//! (docs/spec/object-model.md の「凍結した領域」)。検査モードは、確かめられる違反を `Err` で返す。各メソッドの
//! `# Safety` には、速いモードが確かめず検査モードが `Err` にする条件も書く。

mod chain;
pub(crate) mod check;
mod core;
mod ctx;
mod field;
mod graph;
mod handover;
pub(crate) mod inv;
mod model;
mod proof;
mod reclaim;
mod recover;
mod release;
mod reuse;
mod safe;
pub(crate) mod share;
mod states;
mod string;
mod transfer;
mod unboxed;
mod walk;

#[cfg(test)]
mod tests;

use std::marker::PhantomData;
use std::mem::{self, ManuallyDrop};
use std::sync::Arc;

use crate::alloc::FREE_META;
use crate::alloc::{PagePin, Pages, page_of, pin_page, too_large};
#[cfg(verus_only)]
use crate::alloc::{page_base, region_cap, region_ptr};
use crate::control::{Control, IdCounts, Owners};
use crate::error::HeapError;
use crate::foreign;
#[cfg(verus_keep_ghost)]
use crate::frozen::RegionPerms;
use crate::frozen::{Frozen, not_a_descendant};
#[cfg(verus_only)]
use crate::layout::slot_offset_spec;
use crate::layout::{BOX_VALUE_WORD, BOX_WORDS, HEADER_WORDS, WORD_BYTES};
use crate::meta::{self, BlockPerm, Header, Kind, Meta, meta_ptr, rc_ptr, slot_ptr};
#[cfg(verus_only)]
use crate::meta::{bits_kind, bits_lin, bits_scan, bits_tag, bits_wf};
use crate::mode::Mode;
use crate::rc::{self, DecrefStep, DupStep};
#[cfg(verus_only)]
use crate::rc::{Obj, decref_next};
use crate::remote::{carved_word, page_sink_of, remote_push, sink_enter, sink_pushing};
use crate::word::Word;
use graph::Seen;
use vstd::prelude::*;
use vstd::raw_ptr::ptr_mut_write;
#[cfg(verus_keep_ghost)]
use vstd::shared::Shared;

pub use ctx::{
    BEAT, CTX_CLOCK, CTX_FAULT, CTX_JMP, CTX_STACK_LIMIT, CTX_STOP, CTX_YIELD_ABORT,
    CTX_YIELD_TARGET, Ctx, CtxStats, IDLE, MaskItem,
};
pub use reuse::Token;
// host.rs の文字列の行の読みも、`\n` を T13 の走査で探す (docs/spec/object-model.md の「`unsafe` の核」)
pub(crate) use ctx::positions::find_byte;

use crate::foreign::{finalizer_of, run_finalizer};
#[cfg(verus_only)]
use crate::word::lemma_aligned_is_ptr;
#[cfg(verus_only)]
use chain::listed;
#[cfg(verus_only)]
use check::ALIVE_STATE;
use check::{PREFIX_WORDS, UNCOUNTED, init_prefix, mark_freed};
#[cfg(verus_only)]
use field::field_edges;
#[cfg(verus_only)]
use handover::handover;
#[cfg(verus_only)]
use inv::{
    p_code, p_count, p_filled, p_first, p_init, p_kind, p_meta, p_owner, p_scanned, p_word,
    state_code,
};
#[cfg(verus_only)]
use model::BlockState;
use model::{Model, Pos};

verus! {

/// 検査モードだけで数える仕事の回数 (docs/spec/object-model.md の「モードの選び方」)。ダミーの1つも数に入る。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Stats {
    pub rc_increments: u64,
    pub rc_decrements: u64,
    pub allocations: u64,
    /// 生きている箱 (token の箱を含む) の数。
    pub live: u64,
    pub peak_live: u64,
    /// `share` が rc を負にした物体の数。すでに共有の物体は数えない。
    pub shared: u64,
    /// このヒープが、ほかのヒープのページの物体を空けてそのヒープに返した数 (docs/spec/object-model.md の
    /// 「別のスレッドからの解放」)。
    pub remote_frees: u64,
    /// ほかのスレッドが空けたこのヒープのページの物体を、取り込んだ数。
    pub reclaimed: u64,
}

/// ヒープの証明の対象になる部分。不変条件はこの部分の上で書くので、`Heap` のほかの欄 (数の記録、作業リストなど) を
/// 書き換えても不変条件はそのまま保たれる。
// ghost の欄は Verus の外のビルドでは読まないので、使わないことの警告を止める
#[cfg_attr(not(verus_keep_ghost), allow(dead_code))]
pub(crate) struct Core {
    pub(crate) pages: Pages,
    /// 呼ぶ側に渡したブロック (生きている物体、構築中の物体、検査モードの隔離したブロック) の権限。
    pub(crate) perms: Tracked<Map<usize, BlockPerm>>,
    pub(crate) model: Ghost<Model>,
    /// 付ける操作 (`attach`) のほかは、どの操作も変えない欄。
    pub(crate) env: Tracked<Env>,
}

/// ヒープの操作が変えない ghost の値。検査モードかと、付けた凍結した塊の権限の写しである。まとめて1つの欄にすると、
/// 操作の前後の枠の述語は、この欄が等しいとだけ書けば済む。
// 仕様だけで使う型。Verus の外のビルドでも型は残るので、使わないことの警告を止める
#[cfg_attr(not(verus_keep_ghost), allow(dead_code))]
pub(crate) tracked struct Env {
    /// 検査モードか。`Heap` の `M::CHECKED` に等しい。
    pub(crate) ghost checked: bool,
    /// 付けた塊の権限の写し。`Heap` の `region` の欄の `Arc` が指す塊から写す。
    // vstd の `Shared` は Verus のビルドにだけある
    #[cfg(verus_keep_ghost)]
    pub(crate) tracked region: Option<Shared<RegionPerms>>,
}

impl Env {
    /// 塊を付けていない値。
    pub(crate) proof fn new(checked: bool) -> (tracked e: Env)
        ensures
            e.checked == checked,
            e.region is None,
    {
        Env {
            checked,
            #[cfg(verus_keep_ghost)]
            region: None,
        }
    }

    /// 付けた塊の権限を借りる。
    pub(crate) proof fn tracked_region(tracked &self) -> (tracked r: &RegionPerms)
        requires
            self.region is Some,
        ensures
            *r == self.region->0@,
    {
        self.region.tracked_borrow().borrow()
    }
}

/// 1つのスレッドが使うヒープ。語を受けるどの`unsafe`の操作にも、次の条件が加わる。1つの共有の物体に届くヒープの
/// うち同時に使われるものは、合わせて`MAX_WORKERS + 1`個以下でなければならず、それは呼ぶ側が守る。共有の数を動かす
/// 操作(`dup`、`decref`、`release`、解放の連鎖、文字列とバイト列の連結など)では、判定から加減算までの間に同じ数を
/// 争うスレッドの数が、rcの境目の幅に収まらなければならないためである。runはヒープをworkerとメインのworkerにだけ
/// 持たせ、workerを`MAX_WORKERS`個までにする(docs/spec/object-model.mdの「核の操作」と「上限」)。
pub struct Heap<M: Mode> {
    /// 解放の連鎖の作業リスト。使い回して、解放のたびに確保しない。
    // `work`のオフセットは16の倍数でなければならない。`release_children`がこれを16バイトのロードで入れ替えるためである。
    // ほかのオフセットではarm64のロードがオフセットを取れず、呼び出しごとにレジスタ1つと保存するレジスタの組1つを余計に使う。
    // Rustは欄の順を決めないので、オフセットは欄の置き場所に頼らず、このファイルの終わりのassertで確かめる
    // (docs/implementation/benchmarks.mdの「`eml_heap`のインライン化」)
    work: Vec<Word>,
    core: Core,
    /// 付けた凍結した塊。`core` の塊の権限の写しは、この `Arc` が生かす塊から写す。
    // `Heap` を落とすときは、後始末の後で `release_region` に渡して手放す。欄の後始末として `Arc` を手放す処理が展開
    // されると、計測のプログラムで文字列の操作と `release` が呼ぶ側に展開されなくなり、`append` の命令の数が2.5倍に
    // なったためである (docs/implementation/benchmarks.md の「`eml_heap` のインライン化」)
    region: ManuallyDrop<Option<Arc<Frozen<M>>>>,
    worker: u32,
    /// 検査モードの、このヒープの所有者の表の写し (docs/spec/object-model.mdの「論理的なworker ID」)。速いモードでは
    /// 何も持たない写しのまま触れない。
    // 数は証明の対象にせず、`Owners::check`が数え直して確かめる。数の誤りは診断の誤りで、メモリの安全には関わらないので、
    // モデルを広げる費用に見合わないためである
    owned: IdCounts,
    /// 検査モードの構築中の物体のブロックの番地。なければ 0 で、速いモードではいつも 0 である。
    // 検査モードの前置きの状態は構築中と生存を分けないので、`set_field` と `set_raw` が、構築中でない rc 0 以下の物体
    // (不死の物体と共有の物体) を断るのに使う (docs/spec/object-model.md の「核の操作」)
    building: usize,
    /// `share` のたどりの印付け、移し替え、所有者だけのスタック。使い回す。`transfer_back` は、印付けのスタックを
    /// 裏返しのスタックに、所有者だけのスタックをそのまま使う。
    mark_stack: Vec<*mut Header>,
    move_stack: Vec<*mut Header>,
    own_stack: Vec<*mut Header>,
    /// 検査モードの `share` と `transfer_back` が訪れた物体の番地。最初に使うときに作り、その後は使い回す。
    seen: Seen,
    /// 検査モードの token の表。項目は箱と、`into_token` のときの世代の番号である。
    tokens: Vec<Option<(*mut Header, u32)>>,
    dummy: Word,
    /// 検査モードで隔離した (使い回さない) ブロックのバイト数。
    quarantined: usize,
    stats: Stats,
    // `Heap` を `Sync` にしない印。Verus は `Cell` を受け付けないので、生のポインタで表す
    _mode: PhantomData<(M, *mut ())>,
}

/// ペイロードの語の数から、ヘッダを含む物体の語の数を出す。空いたブロックのペイロードの先頭に空きリストのポインタを
/// 置くので、ペイロードは少なくとも1語にする。
#[inline]
fn object_words(payload_words: usize) -> (r: usize)
    ensures
        r == HEADER_WORDS + if payload_words == 0 {
            1
        } else {
            payload_words as int
        },
{
    let payload = if payload_words == 0 {
        1
    } else {
        payload_words
    };
    // ふだんのビルドで桁あふれが回ると小さいブロックを取り、安全な `alloc_data` がその先まで書いてしまう
    // (docs/spec/object-model.md の「ページ」)
    match HEADER_WORDS.checked_add(payload) {
        Some(n) => n,
        None => too_large(),
    }
}

/// 検査モードの ID ごとの数を、`from` から `to` へ1つ移す。rc が正の物体の持ち主を書き換えたときに呼ぶ。
pub(crate) fn move_owned(owned: &mut IdCounts, from: u32, to: u32) {
    if from != to {
        owned.count_id(from, false);
        owned.count_id(to, true);
    }
}

// 出していないIDや退いたIDをまた退かせると、退いたIDの列に同じIDが2つ入り、2つの子が同じIDで動いて、子の間の
// 所有者の検査が効かなくなる。呼ぶ側 (実行系) の誤りなので、新しい誤りの種類を足さずに止める (信頼の一覧のT5)。
// 状態を変える前に呼ぶ (T7)
#[verifier::external_body]
#[cold]
fn bad_retire(id: u32) -> ! {
    panic!("retire_worker({id}) on an ID that is the base ID, not handed out, or already retired")
}

// ID の数が `u32` の上限に届くのは、退かせずに 2^32 - 1 回 fork したときだけで、正しいプログラムでは起きないので、
// 新しい誤りの種類を足さずに止める (信頼の一覧の T5)。状態を変える前に呼ぶ (T7)
#[verifier::external_body]
#[cold]
fn too_many_workers() -> ! {
    panic!("2^32 - 1 logical workers are live at once")
}

/// 解放の連鎖が子について返しうる誤り。モデルは不死の物体の外の参照の数、共有の物体の `lin` ビット、子の持ち主を
/// 持たないので、モデルが合っていても、検査モードは連鎖が手放す子にこれらを見つけうる (docs/spec/object-model.md
/// の「検査モードの約束」)。
pub open spec fn chain_err<T>(r: Result<T, HeapError>) -> bool {
    ||| r == Err::<T, HeapError>(HeapError::ImmortalOverRelease)
    ||| r == Err::<T, HeapError>(HeapError::LinShared)
    ||| r matches Err(HeapError::WrongOwner { .. })
}

/// `lo` 語目から `hi` 語目の手前まで、`()` を書いてある。
pub(crate) open spec fn unit_filled(p: BlockPerm, lo: int, hi: int) -> bool {
    forall|j: int|
        #![trigger p_init(p, j)]
        lo <= j < hi ==> p_init(p, j) && p_word(p, j).bits_spec() == 1
}

/// ブロック `h` のペイロードの [from, to) の語に 0 を書く。ほかの語と欄は変えない。
fn fill_zero(
    h: *mut Header,
    Tracked(perm): Tracked<&mut BlockPerm>,
    from: usize,
    to: usize,
    Ghost(cap): Ghost<nat>,
    Ghost(prefixed): Ghost<bool>,
)
    requires
        old(perm).wf(h, cap, prefixed),
        from <= to <= cap,
        h@.addr + crate::layout::slot_offset_spec(cap as int) <= usize::MAX,
    ensures
        final(perm).wf(h, cap, prefixed),
        final(perm).rc == old(perm).rc,
        final(perm).meta == old(perm).meta,
        final(perm).prefix == old(perm).prefix,
        final(perm).text == old(perm).text,
        forall|j: int|
            from <= j < to ==> #[trigger] p_init(*final(perm), j) && p_word(
                *final(perm),
                j,
            ).bits_spec() == 0,
        forall|j: int| !(from <= j < to) ==> #[trigger] final(perm).slots[j] == old(perm).slots[j],
{
    let ghost start = *perm;
    let mut i = from;
    while i < to
        invariant
            perm.wf(h, cap, prefixed),
            perm.rc == start.rc,
            perm.meta == start.meta,
            perm.prefix == start.prefix,
            perm.text == start.text,
            from <= i <= to <= cap,
            h@.addr + crate::layout::slot_offset_spec(cap as int) <= usize::MAX,
            forall|j: int|
                from <= j < i ==> #[trigger] p_init(*perm, j) && p_word(*perm, j).bits_spec() == 0,
            forall|j: int| !(from <= j < i) ==> #[trigger] perm.slots[j] == start.slots[j],
        decreases to - i,
    {
        let ghost before = *perm;
        let zero = Word::from_bits(0);
        let tracked mut slot = perm.slots.tracked_remove(i as int);
        ptr_mut_write(slot_ptr(h, i), Tracked(&mut slot), zero);
        proof {
            perm.slots.tracked_insert(i as int, slot);
            assert(perm.slots =~= before.slots.insert(i as int, slot));
            assert forall|j: int| from <= j < i + 1 implies #[trigger] p_init(*perm, j) && p_word(
                *perm,
                j,
            ).bits_spec() == 0 by {
                if j != i {
                    assert(p_init(before, j));
                }
            }
        }
        i += 1;
    }
}

/// `()` を書いた範囲は、その範囲の語を変えなければ残る。
#[verifier::spinoff_prover]
proof fn lemma_unit_filled_frame(before: BlockPerm, after: BlockPerm, lo: int, hi: int)
    requires
        unit_filled(before, lo, hi),
        forall|j: int| lo <= j < hi ==> #[trigger] after.slots[j] == before.slots[j],
        forall|j: int| lo <= j < hi ==> #[trigger] after.slots.contains_key(j),
    ensures
        unit_filled(after, lo, hi),
{
    assert forall|j: int| #![trigger p_init(after, j)] lo <= j < hi implies p_init(after, j)
        && p_word(after, j).bits_spec() == 1 by {
        assert(after.slots[j] == before.slots[j]);
        assert(p_init(before, j));
    }
}

/// `()` を書いた範囲は、次の語に `()` を書くと1語伸びる。
#[verifier::spinoff_prover]
proof fn lemma_unit_filled_extend(before: BlockPerm, after: BlockPerm, lo: int, hi: int)
    requires
        unit_filled(before, lo, hi),
        after.slots == before.slots.insert(hi, after.slots[hi]),
        after.slots[hi].is_init(),
        after.slots[hi].value().bits_spec() == 1,
    ensures
        unit_filled(after, lo, hi + 1),
{
    let m = before.slots.insert(hi, after.slots[hi]);
    assert forall|j: int| #![trigger p_init(after, j)] lo <= j < hi + 1 implies p_init(after, j)
        && p_word(after, j).bits_spec() == 1 by {
        if j != hi {
            assert(p_init(before, j));
            assert(m.contains_key(j) && m[j] == before.slots[j]);
        } else {
            assert(m.contains_key(hi) && m[hi] == after.slots[hi]);
        }
    }
}

impl<M: Mode> Heap<M> {
    /// 付けた塊。
    pub closed spec fn region_spec(&self) -> Option<Arc<Frozen<M>>> {
        self.region@
    }

    /// 今の worker の番号。
    pub closed spec fn worker_spec(&self) -> u32 {
        self.worker
    }

    /// まだ何も確保していない。ブロックは rc 0 のダミーだけである。
    pub closed spec fn unused(&self) -> bool {
        forall|b: usize| #[trigger] self.core.dom().contains(b) ==> self.core.rc_of(b) == 0
    }

    /// ヒープの不変条件。検査モードでは安全の条件 (`safe_wf`) で、速いモードではモデルが合っていること
    /// (`consistent`) である (docs/spec/object-model.md の「検査モードの約束」)。
    pub closed spec fn wf(&self) -> bool {
        &&& self.core.checked() == M::CHECKED
        &&& self.region_tied()
        &&& self.tokens@ == self.core.model@.tokens
        &&& M::CHECKED ==> self.core.safe_wf() && self.dummy.is_ptr_spec() && self.core.word_ok(
            self.dummy,
        ) && self.core.dom().contains(self.dummy.bits_spec())
        &&& !M::CHECKED ==> self.consistent()
        &&& self.building_tied()
    }

    /// 構築中の物体の番地の欄は、検査モードではモデルの構築中の物体を表す。
    pub(crate) closed spec fn building_tied(&self) -> bool {
        self.building == if M::CHECKED {
            match self.core.model@.building {
                Some(b) => b,
                None => 0,
            }
        } else {
            0
        }
    }

    /// `core` の塊の権限の写しは、付けた塊の `Arc` が指す塊の権限である。写しは `Arc` が生かすメモリを読むので、写しを
    /// 持つ間は `Arc` も持つ。
    pub(crate) closed spec fn region_tied(&self) -> bool {
        match self.region@ {
            None => self.core.env@.region is None,
            Some(a) => self.core.env@.region matches Some(s) && s@ == (*a).view_perms(),
        }
    }

    /// モデルが合っている。抽象のモデルとの対応 (`full`) が成り立ち、空ける途中の物体がなく、ダミーは生きている。
    pub closed spec fn consistent(&self) -> bool {
        &&& self.core.full()
        &&& self.core.quiet()
        &&& self.dummy_wf()
    }

    closed spec fn dummy_wf(&self) -> bool {
        let d = self.dummy.bits_spec();
        &&& self.dummy.is_ptr_spec()
        &&& self.core.word_ok(self.dummy)
        &&& self.core.dom().contains(d)
        &&& self.core.state(d) == BlockState::Live
        &&& self.core.rc_of(d) == 0
        &&& self.core.kind(d) == Kind::BigInt
    }

    // API の前提の述語。ヒープの証明の部分 (`Core`) の述語を、そのまま見せる
    /// 構築中の物体がない。
    pub closed spec fn settled(&self) -> bool {
        self.core.model@.building is None
    }

    pub closed spec fn kind_of(&self, w: Word) -> Kind {
        self.core.kind(w.bits_spec())
    }

    /// 走査する語の数。
    pub closed spec fn count_of(&self, w: Word) -> int {
        self.core.count(w.bits_spec())
    }

    pub closed spec fn dummy_word(&self) -> Word {
        self.dummy
    }

    /// `old` の構築中の物体を生きている物体にし、rc と前置きの数の値だけを変えた (`dup`)。
    pub closed spec fn values_moved(&self, old: Heap<M>) -> bool {
        &&& self.core.values_changed(old.core.settled_view())
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
    }

    /// `dup` の前提がみな成り立ち、モデルが合っている。
    pub closed spec fn dup_ok(&self, w: Word) -> bool {
        &&& self.consistent()
        &&& self.settleable()
        &&& self.readable(w)
        &&& w.is_ptr_spec() ==> !self.lin_of(w)
        &&& self.owned(w)
    }

    /// `release` の前提がみな成り立ち、モデルが合っている。
    pub closed spec fn release_ok(&self, w: Word, tag: u16, keep: Seq<bool>) -> bool {
        &&& self.consistent()
        &&& self.settleable()
        &&& self.holds(w)
        &&& self.layout_of(w, tag, keep.len() as int)
        &&& self.rc_value(w) < 0 ==> !self.lin_of(w)
        &&& self.owned(w)
        &&& forall|i: int|
            #![trigger keep[i]]
            0 <= i < keep.len() && keep[i] ==> {
                let c = self.scanned_word(w, i);
                &&& c.is_ptr_spec() ==> !self.lin_of(c)
                &&& self.owned(c)
            }
    }

    /// `decref` の前提がみな成り立ち、モデルが合っている。
    pub closed spec fn decref_ok(&self, w: Word) -> bool {
        &&& self.consistent()
        &&& self.settleable()
        &&& self.holds(w)
        &&& w.is_ptr_spec() && self.rc_value(w) < 0 ==> !self.lin_of(w)
        &&& self.owned(w)
    }

    /// `old` で生きていた `w` のほかの物体は、同じブロックのまま生きている。行を読むループが、伸ばすたびに呼ぶ前の
    /// 物体を空けていないことをつなぐのに使う。`heap::ctx` の証明から開くので、ここに置く。
    pub closed spec fn others_kept(&self, old: Heap<M>, w: Word) -> bool {
        forall|b: usize|
            #![trigger old.core.has(b)]
            old.core.has(b) && old.core.settled_state(b) == BlockState::Live && b != w.bits_spec()
                ==> self.core.has(b) && self.core.settled_state(b) == BlockState::Live
                && self.core.block(b) == old.core.block(b)
    }

    /// 構築中の物体を生きている物体にしただけのヒープ。`settle` は速いモードでは実行の時に何もせず、検査モードでも構築中の
    /// 物体の番地を消すだけなので、物体を受ける操作が状態を変える前に `Err` を返すと、ヒープはこれになる。
    pub closed spec fn settled_heap(&self) -> Heap<M> {
        Heap { core: self.core.settled_view(), building: 0, ..*self }
    }

    /// token の表は変わらない。
    pub closed spec fn same_tokens(&self, old: Heap<M>) -> bool {
        &&& self.tokens == old.tokens
        &&& self.core.model@.tokens == old.core.model@.tokens
    }

    /// 物体とその数は変わらない。変わってよいのは、不死の物体の外に出ている参照の数 (docs/spec/object-model.md の
    /// 「不死の物体の数え方」) だけである。
    pub closed spec fn same_objects(&self, old: Heap<M>) -> bool {
        &&& self.core.recounted(old.core)
        &&& self.dummy == old.dummy
        &&& self.region == old.region
    }

    /// 物体とその中身、rc、持ち主と仕事の回数が `old` と同じである。違ってよいのは worker と、検査モードの ID の
    /// 割り当ての欄 (証明の対象にしない) だけである。
    pub closed spec fn same_contents(&self, old: Heap<M>) -> bool {
        &&& self.core == old.core
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.stats == old.stats
    }

    /// 中身が同じヒープは、worker によらない述語も同じである。
    pub(crate) proof fn lemma_same_contents(&self, old: Heap<M>)
        requires
            self.same_contents(old),
        ensures
            self.consistent() == old.consistent(),
            self.settleable() == old.settleable(),
            self.safe_settleable() == old.safe_settleable(),
            self.words_kept(old),
            forall|w: Word| #[trigger] self.readable(w) == old.readable(w),
    {
    }

    pub closed spec fn readable(&self, w: Word) -> bool {
        self.core.readable(w)
    }

    /// `w` の物体が生きているなら、局所の物体である (rc が正)。ほかのスレッドが読めない物体にだけ書くための前提で、
    /// 構築中の物体と、生きていない物体 (検査モードが書く前に断る) もこれを満たす。検査モードは `NotWritable` で確かめる。
    pub closed spec fn unshared(&self, w: Word) -> bool {
        self.core.state(w.bits_spec()) == BlockState::Live ==> self.core.rc_of(w.bits_spec()) > 0
    }

    /// `w` は即値か、このヒープが確保したブロックか、付けた塊のブロックを指す (安全の前提)。検査モードでは、空けた
    /// ブロックも含む。
    pub closed spec fn word_in(&self, w: Word) -> bool {
        self.core.word_ok(w)
    }

    /// 構築中の物体はないか、書き終えている (安全の前提)。
    pub closed spec fn safe_settleable(&self) -> bool {
        self.core.safe_settleable()
    }

    /// モデルが合っていて、`w` が生きている物体で持ち主が今の worker なら、検査モードの生存と持ち主の検査は通る。
    proof fn lemma_checks_pass(&self, w: Word)
        requires
            self.wf(),
            w.is_ptr_spec(),
            self.word_in(w),
        ensures
            self.consistent() && self.settleable() && self.readable(w) ==> (self.core.state(
                w.bits_spec(),
            ) == BlockState::Live || self.core.state(w.bits_spec()) == BlockState::Building),
            self.consistent() && self.owned(w) && M::CHECKED && (self.core.state(w.bits_spec())
                == BlockState::Live || self.core.state(w.bits_spec()) == BlockState::Building)
                && self.core.rc_of(w.bits_spec()) > 0 ==> p_owner(self.core.perm(w.bits_spec()))
                == self.worker,
    {
        if self.consistent() {
            if self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
            if M::CHECKED {
                self.core.lemma_code_state(w.bits_spec());
            }
        }
    }

    /// 構築中の物体の「残した」語を辺に数えた見方で、呼ぶ側が数えた参照を持つ。
    pub closed spec fn holds(&self, w: Word) -> bool {
        self.core.settled_view().holds(w)
    }

    pub closed spec fn settleable(&self) -> bool {
        self.core.settleable()
    }

    /// `alloc` と `alloc_immortal` の後の状態。`w` は構築中の物体である。
    pub closed spec fn built(
        &self,
        old: Heap<M>,
        w: Word,
        meta: Meta,
        rc: i32,
        payload_words: usize,
    ) -> bool {
        let h = w.bits_spec();
        &&& self.wf()
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
        &&& w.is_ptr_spec()
        &&& self.core.word_ok(w)
        &&& !old.core.dom().contains(h)
        &&& self.core.dom() == old.core.dom().insert(h)
        &&& self.core.state(h) == BlockState::Building
        &&& self.core.model@.building == Some(h)
        &&& self.core.model@.written[h] == Set::<int>::empty()
        &&& self.core.meta_bits(h) == meta.bits_spec()
        &&& self.core.rc_of(h) == rc
        &&& self.core.cap(h) >= payload_words
        &&& old.consistent() && old.settleable() ==> {
            &&& self.consistent()
            &&& self.core.frame(old.core)
            &&& rc != 0 ==> self.core.ext(h) == 1
        }
    }

    /// `alloc_string_immortal`、`alloc_bytes_immortal`、`alloc_array_immortal` の後の状態。`w` は rc 0 の生きている
    /// 物体で、検査モードの外に出ている参照の数は 0 である。
    pub closed spec fn made_immortal(&self, old: Heap<M>, w: Word) -> bool {
        let h = w.bits_spec();
        &&& self.wf()
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
        &&& self.core.model@.building is None
        &&& w.is_ptr_spec()
        &&& self.core.word_ok(w)
        &&& !old.core.dom().contains(h)
        &&& self.core.dom() == old.core.dom().insert(h)
        &&& self.core.state(h) == BlockState::Live
        &&& self.core.rc_of(h) == 0
        &&& M::CHECKED ==> p_owner(self.core.perm(h)) == 0
        &&& old.consistent() && old.settleable() ==> {
            &&& self.consistent()
            &&& self.core.frame(old.core)
        }
    }

    /// `alloc_data`、`alloc_int` の後の状態。`w` は生きている物体で、呼ぶ側がその参照を1つ持つ。
    pub closed spec fn made(&self, old: Heap<M>, w: Word) -> bool {
        let h = w.bits_spec();
        &&& self.wf()
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
        &&& self.core.model@.building is None
        &&& w.is_ptr_spec()
        &&& self.core.word_ok(w)
        &&& !old.core.dom().contains(h)
        &&& self.core.dom() == old.core.dom().insert(h)
        &&& self.core.state(h) == BlockState::Live
        &&& self.core.rc_of(h) == 1
        &&& old.consistent() && old.settleable() ==> {
            &&& self.consistent()
            &&& self.core.frame(old.core)
            &&& self.core.holds(w)
            &&& self.core.ext(h) == 1
        }
    }

    /// ダミーの物体と、検査モードの数を除いて、空のヒープ。上限のない新しい `Control` にページを数える。
    pub fn new() -> (r: Heap<M>)
        ensures
            r.wf(),
            r.consistent(),
            r.settled(),
    {
        Self::with_control(Control::unbounded())
    }

    /// `new`と同じ空のヒープで、ページをセッションの`control`に数える。検査モードでは、自分だけの新しい所有者の表で
    /// 数える。
    pub fn with_control(control: Arc<Control>) -> (r: Heap<M>)
        ensures
            r.wf(),
            r.consistent(),
            r.settled(),
            r.region_spec() is None,
            r.worker_spec() == 0,
            r.unused(),
    {
        let owned = if M::CHECKED {
            IdCounts::alone()
        } else {
            IdCounts::detached()
        };
        Self::counting(control, owned)
    }

    /// `with_control`と同じ空のヒープで、検査モードでは`owners`の表で数える。物体がヒープの間を移るので、実行系は1つの
    /// runかセッションのヒープを1つのハンドルで作る (docs/spec/object-model.mdの「論理的なworker ID」)。
    ///
    /// # Panics
    /// 検査モードで、`owners`が表を持たないとき、つまり速いモードのヒープのハンドルのとき。
    pub fn with_owners(control: Arc<Control>, owners: &Owners) -> (r: Heap<M>)
        ensures
            r.wf(),
            r.consistent(),
            r.settled(),
            r.region_spec() is None,
            r.worker_spec() == 0,
            r.unused(),
    {
        let owned = if M::CHECKED {
            IdCounts::of(owners)
        } else {
            IdCounts::detached()
        };
        Self::counting(control, owned)
    }

    /// `with_control`と`with_owners`の本体。所有者の表の写しが`owned`である空のヒープ。
    fn counting(control: Arc<Control>, owned: IdCounts) -> (r: Heap<M>)
        ensures
            r.wf(),
            r.consistent(),
            r.settled(),
            r.region_spec() is None,
            r.worker_spec() == 0,
            r.unused(),
    {
        let mut heap = Heap {
            core: Self::empty_core(control),
            region: ManuallyDrop::new(None),
            worker: 0,
            owned,
            building: 0,
            work: Vec::new(),
            mark_stack: Vec::new(),
            move_stack: Vec::new(),
            own_stack: Vec::new(),
            seen: Seen::none(),
            tokens: Vec::new(),
            dummy: Word::EMPTY,
            quarantined: 0,
            stats: Stats {
                rc_increments: 0,
                rc_decrements: 0,
                allocations: 0,
                live: 0,
                peak_live: 0,
                shared: 0,
                remote_frees: 0,
                reclaimed: 0,
            },
            _mode: PhantomData,
        };
        heap.put_dummy();
        heap
    }

    /// ブロックを持たない `Core`。
    fn empty_core(control: Arc<Control>) -> (r: Core)
        ensures
            r.full(),
            r.safe_wf(),
            r.dom() == Set::<usize>::empty(),
            r.checked() == M::CHECKED,
            r.model@.building is None,
            r.model@.tokens == Seq::<Option<(*mut Header, u32)>>::empty(),
            r.env@.region is None,
    {
        let core = Core {
            pages: Pages::new(
                if M::CHECKED {
                    PREFIX_WORDS
                } else {
                    0
                },
                control,
            ),
            perms: Tracked(Map::tracked_empty()),
            model: Ghost(
                Model {
                    state: Map::empty(),
                    refs: Map::empty(),
                    edges: Map::empty(),
                    stuck: Map::empty(),
                    owner: Map::empty(),
                    written: Map::empty(),
                    kept: Set::empty(),
                    building: None,
                    tokens: Seq::empty(),
                },
            ),
            env: Tracked(Env::new(M::CHECKED)),
        };
        proof {
            core.lemma_empty();
            core.lemma_safe_empty();
        }
        core
    }

    /// ブロックを持たない中身に、ダミーを置く。
    fn put_dummy(&mut self)
        requires
            old(self).core.full(),
            old(self).core.safe_wf(),
            old(self).core.dom() == Set::<usize>::empty(),
            old(self).core.checked() == M::CHECKED,
            old(self).core.model@.building is None,
            old(self).tokens@ == old(self).core.model@.tokens,
            old(self).region_tied(),
            old(self).building == 0,
        ensures
            final(self).wf(),
            final(self).consistent(),
            final(self).settled(),
            final(self).region == old(self).region,
            final(self).worker == old(self).worker,
            final(self).unused(),
    {
        // ダミーは値 0 の BigInt の不死の物体で、検査モードでも数えない (docs/spec/object-model.md の「ダミーの値」)
        let (h, Tracked(perm)) = self.alloc_header(
            BOX_WORDS,
            0,
            Meta::new(0, 0, Kind::BigInt, false),
        );
        let tracked mut perm = perm;
        let tracked mut slot = perm.slots.tracked_remove(BOX_VALUE_WORD as int);
        ptr_mut_write(slot_ptr(h, BOX_VALUE_WORD), Tracked(&mut slot), Word::from_bits(0));
        proof {
            perm.slots.tracked_insert(BOX_VALUE_WORD as int, slot);
        }
        if M::CHECKED {
            let tracked mut pre = perm.prefix.tracked_unwrap();
            ptr_mut_write(meta::prefix_first_ptr(h), Tracked(&mut pre.first), UNCOUNTED);
            proof {
                perm.prefix = Some(pre);
            }
        }
        proof {
            check::lemma_alive_code();
        }
        self.core.publish(Ghost(h), Tracked(perm), Ghost(BlockState::Live), Ghost(0));
        self.dummy = Word::from_ptr(h);
        proof {
            crate::word::lemma_aligned_is_ptr(h@.addr);
            assert(self.core.word_ok(self.dummy));
            assert(self.dummy_wf());
            assert forall|b: usize| #[trigger] self.core.dom().contains(b) implies self.core.rc_of(
                b,
            ) == 0 by {
                assert(b == h@.addr);
            }
        }
    }

    pub fn dummy(&self) -> (w: Word)
        ensures
            w == self.dummy_word(),
    {
        self.dummy
    }

    pub fn control(&self) -> &Arc<Control> {
        self.core.pages.control()
    }

    pub fn worker(&self) -> (r: u32)
        ensures
            r == self.worker_spec(),
    {
        self.worker
    }

    /// `self` と `other` は、同じ塊の権限を付けている。
    pub(crate) closed spec fn same_region(&self, other: Heap<M>) -> bool {
        &&& (self.core.env@.region is None) == (other.core.env@.region is None)
        &&& self.core.env@.region matches Some(s) ==> s@ == other.core.env@.region->0@
    }

    /// 同じ`Control`、worker、付けた塊を持つ空のヒープ。回復が写し先にする (docs/spec/object-model.mdの「回復」)。
    /// 検査モードでは新しい所有者の表で数えるので、写した物体はその表で数え、捨てるヒープの数は古い表に残る。
    pub(crate) fn fresh(&self) -> (r: Heap<M>)
        requires
            self.wf(),
        ensures
            r.wf(),
            r.consistent(),
            r.settled(),
            r.unused(),
            r.worker_spec() == self.worker_spec(),
            r.same_region(*self),
    {
        let mut r = Heap::with_control(self.control().clone());
        r.set_worker(self.worker);
        if let Some(a) = &*self.region {
            let c = a.clone();
            assert(*c == **a);
            r.attach(c);
        }
        r
    }

    /// 論理的な worker ID を替える。これから確保する物体の所有者と、所有者の検査の相手になる。
    pub fn set_worker(&mut self, worker: u32)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).worker_spec() == worker,
            final(self).region_spec() == old(self).region_spec(),
            old(self).unused() ==> final(self).unused(),
            old(self).settled() ==> final(self).settled(),
            old(self).consistent() ==> final(self).consistent(),
            final(self).same_objects(*old(self)),
            final(self).same_contents(*old(self)),
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        self.admit_worker(worker);
        self.worker = worker;
        proof {
            self.core.lemma_recounted_refl();
        }
    }

    /// 検査モードで、`id` を使っている ID にする。`set_worker` と `share` の受け手が呼ぶ。
    fn admit_worker(&mut self, id: u32)
        ensures
            *final(self) == (Heap { owned: final(self).owned, ..*old(self) }),
    {
        if M::CHECKED {
            // テストが選んだ ID を `fork_worker` が出さないように、まだ出していない ID と退いた ID の両方から外す
            self.owned.enter_id(id);
        }
    }

    /// `par` の子のための論理的な worker ID を出す。検査モードでは最後に退いた ID を使い回し、なければ新しい ID を
    /// 出す。速いモードでは ID は何の働きもしないので、0 を返して何もしない (docs/spec/object-model.md の
    /// 「論理的な worker ID」)。
    pub fn fork_worker(&mut self) -> (r: u32)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            !M::CHECKED ==> r == 0,
            final(self).worker_spec() == old(self).worker_spec(),
            final(self).region_spec() == old(self).region_spec(),
            old(self).unused() ==> final(self).unused(),
            old(self).settled() ==> final(self).settled(),
            old(self).consistent() ==> final(self).consistent(),
            final(self).same_objects(*old(self)),
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        proof {
            self.core.lemma_recounted_refl();
        }
        if !M::CHECKED {
            return 0;
        }
        match self.owned.fork_id() {
            Some(id) => id,
            None => too_many_workers(),
        }
    }

    /// `par` の子の ID を退かせる。join で右の子の値をすべて移し戻した後に呼ぶ。検査モードでは、その ID の rc が正の
    /// 物体が残っていれば移し戻しの漏れとして `TransferLeak` を返し、ID を使い回さない。残っていなければ ID を
    /// 使い回せるようにする。速いモードでは何もしない。
    ///
    /// `id` は `fork_worker` が出した ID で、0 でなく、まだ退いていない。検査モードはこれを確かめ、破れば panic する。
    ///
    /// その ID の数を変えたどのスレッドからも、この呼び出しへ happens-before の関係がある時点で呼ぶ (`par` では、子が
    /// 結果を Release で公開し、親が Acquire で読む join)。数は Relaxed の atomic なので、そうでなければ数え漏れを
    /// 移し戻しの漏れと見誤る (docs/spec/object-model.md の「論理的な worker ID」)。
    pub fn retire_worker(&mut self, id: u32) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            !M::CHECKED ==> r is Ok,
            r is Err ==> r matches Err(HeapError::TransferLeak { .. }),
            final(self).worker_spec() == old(self).worker_spec(),
            final(self).region_spec() == old(self).region_spec(),
            old(self).unused() ==> final(self).unused(),
            old(self).settled() ==> final(self).settled(),
            old(self).consistent() ==> final(self).consistent(),
            final(self).same_objects(*old(self)),
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        proof {
            self.core.lemma_recounted_refl();
        }
        if !M::CHECKED {
            return Ok(());
        }
        let live = match self.owned.retire_id(id) {
            Some(live) => live,
            None => bad_retire(id),
        };
        if live > 0 {
            let live = if live > u32::MAX as u64 {
                u32::MAX
            } else {
                live as u32
            };
            return Err(HeapError::TransferLeak { worker: id, live });
        }
        Ok(())
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// 書き終えた構築中の物体を、生きている物体にする。実行の時には、速いモードでは何もせず、検査モードでは構築中の物体の番地を消すだけである。
    #[inline(always)]
    fn settle(&mut self)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
        ensures
            *final(self) == old(self).settled_heap(),
            final(self).core.model@.tokens == old(self).core.model@.tokens,
            final(self).tokens == old(self).tokens,
            final(self).wf(),
            old(self).consistent() && old(self).settleable() ==> final(self).consistent(),
            final(self).core.model@.building is None,
            final(self).core.frame(old(self).core),
            final(self).core == old(self).core.settled_view(),
            final(self).core.dom() == old(self).core.dom(),
            final(self).core.pages == old(self).core.pages,
            final(self).dummy == old(self).dummy,
            final(self).region == old(self).region,
            final(self).worker == old(self).worker,
            forall|w: Word| #[trigger] final(self).core.word_ok(w) == old(self).core.word_ok(w),
    {
        let ghost s0 = self.core;
        let ghost c = self.consistent() && self.settleable();
        proof {
            if c {
                reveal(Core::building_wf);
                assert(s0.state(self.dummy.bits_spec()) == BlockState::Live);
            }
        }
        self.core.settle();
        if M::CHECKED {
            self.building = 0;
        }
        proof {
            if c {
                assert forall|b: usize| #[trigger]
                    self.core.dom().contains(b) implies self.core.state(b) != BlockState::Dying by {
                    assert(s0.dom().contains(b));
                }
            }
        }
    }

    // 確保
    /// ブロックを取り、ヘッダと (検査モードでは) 前置きを書く。ペイロードは書かない。ブロックの権限は呼ぶ側に渡し、呼ぶ側が
    /// ペイロードを書いてから `Core::publish` でヒープに入れる。
    #[inline]
    fn alloc_header(&mut self, payload_words: usize, rc: i32, meta: Meta) -> (r: (
        *mut Header,
        Tracked<BlockPerm>,
    ))
        requires
            !M::CHECKED ==> old(self).core.full(),
            M::CHECKED ==> old(self).core.safe_wf(),
            old(self).core.checked() == M::CHECKED,
            meta.kind_spec() != Kind::Free,
        ensures
            final(self).building == old(self).building,
            final(self).core.model@.tokens == old(self).core.model@.tokens,
            final(self).tokens == old(self).tokens,
            old(self).core.full() ==> final(self).core.pending(r.0@.addr),
            M::CHECKED ==> final(self).core.safe_pending(r.0@.addr),
            final(self).core.perms == old(self).core.perms,
            final(self).core.model == old(self).core.model,
            final(self).core.env == old(self).core.env,
            final(self).dummy == old(self).dummy,
            final(self).region == old(self).region,
            final(self).worker == old(self).worker,
            r.0 == final(self).core.block(r.0@.addr),
            final(self).core.pages.carved_block(r.0@.addr),
            final(self).core.cap(r.0@.addr) >= if payload_words == 0 {
                1
            } else {
                payload_words as int
            },
            r.1@.wf(r.0, final(self).core.cap(r.0@.addr), M::CHECKED),
            r.1@.text() == Seq::<u8>::empty(),
            r.1@.rc.is_init() && r.1@.rc.value() == rc,
            r.1@.meta.is_init() && r.1@.meta.value() == meta.bits_spec(),
            bits_wf(meta.bits_spec()),
            bits_kind(meta.bits_spec()) == meta.kind_spec(),
            bits_scan(meta.bits_spec()) == meta.scan_spec(),
            bits_tag(meta.bits_spec()) == meta.tag_spec(),
            bits_lin(meta.bits_spec()) == meta.lin_spec(),
            M::CHECKED ==> r.1@.prefix is Some && r.1@.prefix->0.first.is_init()
                && r.1@.prefix->0.state.is_init() && r.1@.prefix->0.state.value() == ALIVE_STATE
                && r.1@.prefix->0.first.value() == if rc == 0 {
                0
            } else {
                old(self).worker
            },
            r.0@.addr % 8 == 0,
            r.0@.addr >= 8,
            r.0@.addr + crate::layout::slot_offset_spec(final(self).core.cap(r.0@.addr) as int)
                <= usize::MAX,
            forall|b: usize| #[trigger]
                old(self).core.dom().contains(b) ==> final(self).core.block(b) == old(
                    self,
                ).core.block(b) && final(self).core.cap(b) == old(self).core.cap(b),
            forall|w: Word| #[trigger] final(self).core.word_ok(w) == old(self).core.word_ok(w),
    {
        let ghost s0 = self.core;
        let words = object_words(payload_words);
        let (h, Tracked(perm)) = self.core.pages.alloc(words);
        proof {
            self.core.lemma_not_region(h@.addr);
            self.core.lemma_alloc(s0, words, h, perm);
            self.core.pages.lemma_block_bounds(h@.addr);
        }
        let tracked mut perm = perm;
        proof {
            // 確保器は前に使ったブロックの権限を渡すので、前の文字列のバイト列を捨てる (信頼の一覧の T10)
            perm.clear_text();
        }
        ptr_mut_write(rc_ptr(h), Tracked(&mut perm.rc), rc);
        ptr_mut_write(meta_ptr(h), Tracked(&mut perm.meta), meta.bits());
        if M::CHECKED {
            let tracked mut pre = perm.prefix.tracked_unwrap();
            init_prefix(
                h,
                if rc == 0 {
                    0
                } else {
                    self.worker
                },
                Tracked(&mut pre),
            );
            proof {
                perm.prefix = Some(pre);
            }
            if rc > 0 {
                self.owned.count_id(self.worker, true);
            }
            self.stats.allocations = self.stats.allocations.wrapping_add(1);
            self.stats.live = self.stats.live.wrapping_add(1);
            if self.stats.live > self.stats.peak_live {
                self.stats.peak_live = self.stats.live;
            }
        }
        (h, Tracked(perm))
    }

    /// 物体を確保する。ペイロードは呼ぶ側が書く。
    ///
    /// # Safety
    /// `meta` の種類は `Foreign`、`String`、`Bytes`、`Raw`、`Free` のどれでもなく、`scan` は 255 でなく、走査する語はペイロードに
    /// 収まる。呼ぶ側は、ほかのヒープの操作の前に、`meta` に合うペイロード (走査する語、`BigInt` と `Float` なら値) を書く。
    #[inline]
    pub unsafe fn alloc(&mut self, payload_words: usize, meta: Meta) -> (w: Word)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
            !meta.kind_spec().opaque_spec() && meta.kind_spec() != Kind::Free,
            !crate::layout::scan_extended_spec(meta.scan_spec()),
            meta.scan_spec() <= payload_words,
        ensures
            final(self).built(*old(self), w, meta, 1, payload_words),
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        self.alloc_building(payload_words, 1, meta)
    }

    /// 不死の物体を確保する。検査モードでは、外に出ている参照の数を 0 にして作る。
    ///
    /// # Safety
    /// `alloc` と同じ。
    pub unsafe fn alloc_immortal(&mut self, payload_words: usize, meta: Meta) -> (w: Word)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
            !meta.kind_spec().opaque_spec() && meta.kind_spec() != Kind::Free,
            !crate::layout::scan_extended_spec(meta.scan_spec()),
            meta.scan_spec() <= payload_words,
        ensures
            final(self).built(*old(self), w, meta, 0, payload_words),
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        self.alloc_building(payload_words, 0, meta)
    }

    #[inline]
    fn alloc_building(&mut self, payload_words: usize, rc: i32, meta: Meta) -> (w: Word)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
            rc == 0 || rc == 1,
            !meta.kind_spec().opaque_spec() && meta.kind_spec() != Kind::Free,
            !crate::layout::scan_extended_spec(meta.scan_spec()),
            meta.scan_spec() <= payload_words,
        ensures
            final(self).built(*old(self), w, meta, rc, payload_words),
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        debug_assert!(!matches!(meta.kind(), Kind::Foreign | Kind::String | Kind::Bytes | Kind::Raw | Kind::Free));
        self.settle();
        let ghost s1 = *self;
        let (h, Tracked(perm)) = self.alloc_header(payload_words, rc, meta);
        let tracked mut perm = perm;
        let cap_words = {
            let tracked hdr = self.core.pages.tracked_block_header(h@.addr);
            self.core.pages.cap_in(h, Tracked(hdr))
        };
        proof {
            assert(self.core.pages.in_use().contains(h@.addr));
            assert(!self.core.region_has(h@.addr));
        }
        // 呼ぶ側が書く前の語も初期化しておく。`Data` の語は容量の終わりまで書いてある不変条件のためである
        // (docs/spec/object-model.md の「確保と解放」)
        fill_zero(
            h,
            Tracked(&mut perm),
            0,
            cap_words,
            Ghost(self.core.cap(h@.addr)),
            Ghost(M::CHECKED),
        );
        proof {
            assert(cap_words == self.core.cap(h@.addr));
            inv::lemma_filled(perm, self.core.cap(h@.addr));
        }
        let ghost mid = self.core;
        proof {
            check::lemma_alive_code();
        }
        self.core.publish(Ghost(h), Tracked(perm), Ghost(BlockState::Building), Ghost(self.worker));
        let w = Word::from_ptr(h);
        if M::CHECKED {
            self.building = w.bits();
        }
        proof {
            if old(self).consistent() && old(self).settleable() {
                self.lemma_dummy_kept(s1);
                self.core.lemma_frame_chain(mid, s1.core, old(self).core);
            } else {
                self.lemma_published_safe(s1);
            }
            crate::word::lemma_aligned_is_ptr(h@.addr);
        }
        w
    }

    /// 検査モードで新しいブロックを入れた後も、安全の条件とダミーの語は保たれる。
    proof fn lemma_published_safe(&self, s1: Heap<M>)
        requires
            self.building_tied(),
            M::CHECKED,
            s1.wf(),
            self.core.safe_wf(),
            self.tokens@ == self.core.model@.tokens,
            self.core.env == s1.core.env,
            self.dummy == s1.dummy,
            self.region == s1.region,
            forall|w: Word| s1.core.word_ok(w) ==> #[trigger] self.core.word_ok(w),
            s1.core.dom().subset_of(self.core.dom()),
        ensures
            self.wf(),
    {
        assert(s1.core.dom().contains(s1.dummy.bits_spec()));
    }

    /// 検査モードで、ブロックの集まりと確保器を変えない操作の後も、安全の条件とダミーの語は保たれる。
    proof fn lemma_safe_frame(&self, s1: Heap<M>)
        requires
            self.building_tied(),
            M::CHECKED,
            s1.wf(),
            self.core.safe_wf(),
            self.tokens@ == self.core.model@.tokens,
            self.core.env == s1.core.env,
            self.dummy == s1.dummy,
            self.region == s1.region,
            self.core.dom() == s1.core.dom(),
            self.core.pages == s1.core.pages,
        ensures
            self.wf(),
    {
    }

    /// 新しいブロックを入れた後も、ダミーは変わらない。
    proof fn lemma_dummy_kept(&self, s1: Heap<M>)
        requires
            self.building_tied(),
            self.tokens@ == self.core.model@.tokens,
            s1.wf(),
            s1.consistent(),
            self.core.full(),
            M::CHECKED ==> self.core.safe_wf(),
            self.core.env == s1.core.env,
            self.dummy == s1.dummy,
            self.region == s1.region,
            self.core.frame(s1.core),
            s1.core.model@.building is None,
            forall|w: Word| s1.core.word_ok(w) ==> #[trigger] self.core.word_ok(w),
            forall|b: usize| #[trigger]
                self.core.dom().contains(b) && !s1.core.dom().contains(b) ==> self.core.state(b)
                    != BlockState::Dying,
        ensures
            self.wf(),
            self.consistent(),
    {
        assert(s1.core.word_ok(s1.dummy));
        assert(s1.core.dom().contains(s1.dummy.bits_spec()));
        assert forall|b: usize| #[trigger] self.core.dom().contains(b) implies self.core.state(b)
            != BlockState::Dying by {
            if s1.core.dom().contains(b) {
                assert(s1.core.state(b) != BlockState::Dying);
            }
        }
    }

    /// データの物体を作る。走査する語が 255 個以上なら、ペイロードの先頭に数の語を置く。走査する語は、書く前に
    /// 解放の連鎖や `share` が読んでも子をたどらないように、`()` で埋めておく。
    pub fn alloc_data(&mut self, tag: u16, scanned: usize, raw: usize, lin: bool) -> (w: Word)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
        ensures
            final(self).made(*old(self), w),
            final(self).kind_of(w) == Kind::Data,
            final(self).count_of(w) == scanned,
            final(self).tag_of(w) == tag,
            final(self).scan_of(w) == crate::layout::data_scan_spec(scanned as nat, false),
            final(self).lin_of(w) == lin,
            final(self).owned(w),
            forall|i: int|
                crate::layout::data_first_spec(scanned as nat, false) + scanned <= i
                    < crate::layout::data_first_spec(scanned as nat, false) + scanned + raw
                    ==> #[trigger] final(self).raw_at(w, i),
            M::CHECKED ==> forall|i: int| #[trigger]
                final(self).scanned_at(w, i) ==> final(self).set_passes(w, i),
            forall|i: int|
                0 <= i < scanned ==> (#[trigger] final(self).scanned_word(w, i)).bits_spec() == 1,
            M::CHECKED ==> final(self).words_kept(*old(self)),
            final(self).grew(*old(self), w),
    {
        self.alloc_data_ext(tag, scanned, raw, lin, false)
    }

    /// `alloc_data` で、`force` なら走査する語の数によらず数の語を置く。配列はいつも数の語を持つので、`force` で作る
    /// (docs/spec/object-model.md の「配列」)。
    pub fn alloc_data_ext(
        &mut self,
        tag: u16,
        scanned: usize,
        raw: usize,
        lin: bool,
        force: bool,
    ) -> (w: Word)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
        ensures
            final(self).made(*old(self), w),
            final(self).kind_of(w) == Kind::Data,
            final(self).count_of(w) == scanned,
            final(self).tag_of(w) == tag,
            final(self).scan_of(w) == crate::layout::data_scan_spec(scanned as nat, force),
            final(self).lin_of(w) == lin,
            final(self).owned(w),
            forall|i: int|
                crate::layout::data_first_spec(scanned as nat, force) + scanned <= i
                    < crate::layout::data_first_spec(scanned as nat, force) + scanned + raw
                    ==> #[trigger] final(self).raw_at(w, i),
            M::CHECKED ==> forall|i: int| #[trigger]
                final(self).scanned_at(w, i) ==> final(self).set_passes(w, i),
            forall|i: int|
                0 <= i < scanned ==> (#[trigger] final(self).scanned_word(w, i)).bits_spec() == 1,
            M::CHECKED ==> final(self).words_kept(*old(self)),
            final(self).grew(*old(self), w),
    {
        self.alloc_data_rc(tag, scanned, raw, lin, 1, force)
    }

    /// 長さ 0 の配列を、rc 0 の不死の物体として作る。実行系の空の`MutArray`の定数が使う。ほかの配列と同じく
    /// 数の語 (0) を持つ (docs/spec/object-model.md の「凍結した領域」)。
    pub fn alloc_array_immortal(&mut self, lin: bool) -> (w: Word)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
        ensures
            final(self).made_immortal(*old(self), w),
            final(self).kind_of(w) == Kind::Data,
            final(self).count_of(w) == 0,
            final(self).tag_of(w) == 0,
            final(self).scan_of(w) == crate::layout::data_scan_spec(0, true),
            final(self).lin_of(w) == lin,
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        self.alloc_data_rc(0, 0, 0, lin, 0, true)
    }

    /// `alloc_data_ext` を rc `rc` の生きている物体として作る。rc 0 なら不死の物体で、検査モードの外に出ている参照の
    /// 数は 0 から始まる (`alloc_header` が書く)。
    fn alloc_data_rc(
        &mut self,
        tag: u16,
        scanned: usize,
        raw: usize,
        lin: bool,
        rc: i32,
        force: bool,
    ) -> (w: Word)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
            rc == 0 || rc == 1,
        ensures
            rc == 1 ==> final(self).made(*old(self), w),
            rc == 0 ==> final(self).made_immortal(*old(self), w),
            final(self).kind_of(w) == Kind::Data,
            final(self).count_of(w) == scanned,
            final(self).tag_of(w) == tag,
            final(self).scan_of(w) == crate::layout::data_scan_spec(scanned as nat, force),
            final(self).lin_of(w) == lin,
            final(self).owned(w),
            forall|i: int|
                crate::layout::data_first_spec(scanned as nat, force) + scanned <= i
                    < crate::layout::data_first_spec(scanned as nat, force) + scanned + raw
                    ==> #[trigger] final(self).raw_at(w, i),
            M::CHECKED && rc == 1 ==> forall|i: int| #[trigger]
                final(self).scanned_at(w, i) ==> final(self).set_passes(w, i),
            forall|i: int|
                0 <= i < scanned ==> (#[trigger] final(self).scanned_word(w, i)).bits_spec() == 1,
            M::CHECKED ==> final(self).words_kept(*old(self)),
            final(self).grew(*old(self), w),
    {
        let extended = crate::layout::data_extended(scanned, force);
        let scan = crate::layout::data_scan(scanned, force);
        let first = crate::layout::data_first(scanned, force);
        let payload_words = match crate::layout::data_words(scanned, raw, force) {
            Some(n) => n,
            None => too_large(),
        };
        self.settle();
        let ghost s1 = *self;
        let meta = Meta::new(tag, scan, Kind::Data, lin);
        let (h, Tracked(perm)) = self.alloc_header(payload_words, rc, meta);
        let tracked mut perm = perm;
        if extended {
            let tracked mut slot = perm.slots.tracked_remove(crate::layout::COUNT_WORD as int);
            ptr_mut_write(
                slot_ptr(h, crate::layout::COUNT_WORD),
                Tracked(&mut slot),
                Word::from_bits(scanned),
            );
            proof {
                perm.slots.tracked_insert(crate::layout::COUNT_WORD as int, slot);
            }
        }
        let ghost cap = self.core.cap(h@.addr);
        let mut i: usize = 0;
        while i < scanned
            invariant
                perm.wf(h, cap, M::CHECKED),
                perm.rc.is_init() && perm.rc.value() == rc,
                perm.meta.is_init() && perm.meta.value() == meta.bits_spec(),
                h@.addr + crate::layout::slot_offset_spec(cap as int) <= usize::MAX,
                first + scanned <= cap,
                extended == crate::layout::data_extended_spec(scanned as nat, force),
                first == crate::layout::data_first_spec(scanned as nat, force),
                extended ==> p_init(perm, crate::layout::COUNT_WORD as int) && p_word(
                    perm,
                    crate::layout::COUNT_WORD as int,
                ).bits_spec() == scanned,
                unit_filled(perm, first as int, first + i),
                0 <= i <= scanned,
            decreases scanned - i,
        {
            proof {
                if i > 0 {
                    assert(p_init(perm, (first + i - 1) as int));
                    assert(p_word(perm, (first + i - 1) as int).bits_spec() == 1);
                }
            }
            let unit = Word::UNIT;
            proof {
                assert(unit.bits_spec() == 1);
            }
            let ghost before = perm;

            let tracked mut slot = perm.slots.tracked_remove((first + i) as int);
            ptr_mut_write(slot_ptr(h, first + i), Tracked(&mut slot), unit);
            proof {
                assert(slot.is_init());
                assert(slot.value() == unit);
                perm.slots.tracked_insert((first + i) as int, slot);
                assert(perm.slots[(first + i) as int] == slot);
                assert(p_word(perm, (first + i) as int) == unit);
                assert(p_word(perm, (first + i) as int).bits_spec() == 1);
                assert(perm.slots =~= before.slots.insert((first + i) as int, slot));
                lemma_unit_filled_extend(before, perm, first as int, first + i);
                if extended {
                    assert(perm.slots[crate::layout::COUNT_WORD as int]
                        == before.slots[crate::layout::COUNT_WORD as int]);
                }
            }
            i += 1;
        }
        let cap_words = {
            let tracked hdr = self.core.pages.tracked_block_header(h@.addr);
            self.core.pages.cap_in(h, Tracked(hdr))
        };
        proof {
            // 確保器から取ったばかりのブロックは塊のブロックでないので、ペイロードの語の数は確保器のものである
            assert(self.core.pages.in_use().contains(h@.addr));
            assert(!self.core.region_has(h@.addr));
            assert(cap_words == cap);
        }
        let ghost scanned_perm = perm;
        fill_zero(h, Tracked(&mut perm), first + scanned, cap_words, Ghost(cap), Ghost(M::CHECKED));
        proof {
            lemma_unit_filled_frame(scanned_perm, perm, first as int, first + scanned);
            if extended {
                assert(perm.slots[crate::layout::COUNT_WORD as int]
                    == scanned_perm.slots[crate::layout::COUNT_WORD as int]);
            }
            assert forall|j: int| 0 <= j < cap implies #[trigger] p_init(perm, j) by {
                if j < first + scanned {
                    assert(perm.slots[j] == scanned_perm.slots[j]);
                    if j >= first {
                        assert(p_init(scanned_perm, j));
                    }
                }
            }
            inv::lemma_filled(perm, cap);
        }
        let ghost mid = self.core;
        proof {
            assert(i == scanned);
            self.lemma_data_perm(perm, h, meta, first, scanned, extended, force, rc);
        }
        let ghost filled = perm;
        self.core.publish(Ghost(h), Tracked(perm), Ghost(BlockState::Live), Ghost(self.worker));
        let w = Word::from_ptr(h);
        proof {
            crate::word::lemma_aligned_is_ptr(h@.addr);
            assert forall|i: int| 0 <= i < scanned implies (#[trigger] self.scanned_word(
                w,
                i,
            )).bits_spec() == 1 by {
                assert(p_init(filled, first + i));
            }
            if old(self).consistent() && old(self).settleable() {
                self.lemma_dummy_kept(s1);
                self.core.lemma_frame_chain(mid, s1.core, old(self).core);
            } else {
                self.lemma_published_safe(s1);
            }
            assert forall|b: usize|
                #![trigger old(self).core.has(b)]
                old(self).core.has(b) && old(self).core.settled_state(b)
                    == BlockState::Live implies self.grown_block(*old(self), b) by {
                assert(s1.core.has(b));
                assert(b != h@.addr);
            }
        }
        w
    }

    /// 確保の後の、`old` で生きていたブロック `b`。同じブロックと権限と持ち主のまま生きている。
    closed spec fn grown_block(&self, old: Heap<M>, b: usize) -> bool {
        &&& self.core.has(b)
        &&& self.core.settled_state(b) == BlockState::Live
        &&& self.core.block(b) == old.core.block(b)
        &&& self.core.perm(b) == old.core.perm(b)
        &&& self.core.model@.owner[b] == old.core.model@.owner[b]
    }

    /// 確保は生きている物体に触れない。`w` は `old` のブロックでなく、`old` で生きていたブロックは、同じブロックと権限と
    /// 持ち主のまま生きている。モデルが合わない検査モードのヒープでも成り立つので、確保の後に前に確かめた物体を
    /// 読めることを、これで言う。
    pub closed spec fn grew(&self, old: Heap<M>, w: Word) -> bool {
        &&& !old.core.has(w.bits_spec())
        &&& self.worker == old.worker
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& forall|b: usize|
            #![trigger old.core.has(b)]
            old.core.has(b) && old.core.settled_state(b) == BlockState::Live ==> self.grown_block(
                old,
                b,
            )
    }

    /// `alloc_data` が書いたブロックは、生きている物体として正しい。
    proof fn lemma_data_perm(
        &self,
        perm: BlockPerm,
        h: *mut Header,
        meta: Meta,
        first: usize,
        scanned: usize,
        extended: bool,
        force: bool,
        rc: i32,
    )
        requires
            h == self.core.block(h@.addr),
            perm.wf(h, self.core.cap(h@.addr), self.core.checked()),
            perm.prefix matches Some(q) ==> q.first.is_init() && q.state.is_init()
                && q.state.value() == ALIVE_STATE && q.first.value() == if rc == 0 {
                0
            } else {
                self.worker
            },
            perm.rc.is_init(),
            rc == 0 || rc == 1,
            perm.rc.value() == rc,
            perm.meta.is_init() && perm.meta.value() == meta.bits_spec(),
            meta.kind_spec() == Kind::Data,
            bits_wf(meta.bits_spec()),
            bits_kind(meta.bits_spec()) == meta.kind_spec(),
            bits_scan(meta.bits_spec()) == meta.scan_spec(),
            extended == crate::layout::data_extended_spec(scanned as nat, force),
            meta.scan_spec() == crate::layout::data_scan_spec(scanned as nat, force),
            first == crate::layout::data_first_spec(scanned as nat, force),
            first + scanned <= self.core.cap(h@.addr),
            extended ==> p_init(perm, crate::layout::COUNT_WORD as int) && p_word(
                perm,
                crate::layout::COUNT_WORD as int,
            ).bits_spec() == scanned,
            unit_filled(perm, first as int, first + scanned),
            p_filled(perm, self.core.cap(h@.addr)),
        ensures
            self.core.perm_wf(perm, h@.addr, BlockState::Live, Set::empty(), self.worker),
            p_count(perm) == scanned,
            p_first(perm) == first,
    {
        let bits = meta.bits_spec();
        check::lemma_alive_code();
        assert(bits_kind(bits) == Kind::Data);
        assert(bits_scan(bits) == meta.scan_spec());
        assert(p_count(perm) == scanned);
        assert(p_first(perm) == first);
        assert forall|i: int| #[trigger] p_scanned(perm, i) implies self.core.slot_word(
            perm,
            h@.addr,
            i,
        ) by {
            assert(first <= i < first + scanned);
            assert(p_init(perm, i));
            assert(p_word(perm, i).bits_spec() == 1);
            crate::word::lemma_unit_bits();
        }
    }

    /// `Int` を `tobj` に入れる。63 ビットに収まれば即値、収まらなければ `BigInt` の物体にする。
    pub fn alloc_int(&mut self, n: i64) -> (w: Word)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
        ensures
            w.is_imm_spec() ==> *final(self) == *old(self),
            !w.is_imm_spec() ==> final(self).made(*old(self), w) && final(self).kind_of(w)
                == Kind::BigInt && !final(self).lin_of(w) && final(self).owned(w),
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        match Word::int(n) {
            Some(w) => {
                proof {
                    crate::word::lemma_imm_round_trip(n);
                }
                w
            },
            None => {
                self.settle();
                let ghost s1 = *self;
                let (h, Tracked(perm)) = self.alloc_header(
                    BOX_WORDS,
                    1,
                    Meta::new(0, 0, Kind::BigInt, false),
                );
                let tracked mut perm = perm;
                let tracked mut slot = perm.slots.tracked_remove(BOX_VALUE_WORD as int);
                ptr_mut_write(
                    slot_ptr(h, BOX_VALUE_WORD),
                    Tracked(&mut slot),
                    Word::from_bits(n as usize),
                );
                proof {
                    perm.slots.tracked_insert(BOX_VALUE_WORD as int, slot);
                }
                let ghost mid = self.core;
                proof {
                    check::lemma_alive_code();
                }
                self.core.publish(
                    Ghost(h),
                    Tracked(perm),
                    Ghost(BlockState::Live),
                    Ghost(self.worker),
                );
                let w = Word::from_ptr(h);
                proof {
                    if old(self).consistent() && old(self).settleable() {
                        self.lemma_dummy_kept(s1);
                        self.core.lemma_frame_chain(mid, s1.core, old(self).core);
                    } else {
                        self.lemma_published_safe(s1);
                    }
                    crate::word::lemma_aligned_is_ptr(w.bits_spec());
                }
                w
            },
        }
    }

    /// `Float` を `tobj` に入れる。`Int` の即値のような空きのビットがないので、いつも `Float` の物体にする。値の語は
    /// `f64` のビット列で、浮動小数の算術をしないので、`-0.0` と NaN のペイロードもそのまま残る
    /// (docs/spec/object-model.md の「種類」)。
    pub fn alloc_float(&mut self, bits: u64) -> (w: Word)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
        ensures
            final(self).made(*old(self), w) && final(self).kind_of(w) == Kind::Float
                && !final(self).lin_of(w) && final(self).owned(w),
            final(self).float_bits(w) == bits,
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        self.settle();
        let ghost s1 = *self;
        let (h, Tracked(perm)) = self.alloc_header(
            BOX_WORDS,
            1,
            Meta::new(0, 0, Kind::Float, false),
        );
        let tracked mut perm = perm;
        let tracked mut slot = perm.slots.tracked_remove(BOX_VALUE_WORD as int);
        ptr_mut_write(
            slot_ptr(h, BOX_VALUE_WORD),
            Tracked(&mut slot),
            Word::from_bits(bits as usize),
        );
        proof {
            perm.slots.tracked_insert(BOX_VALUE_WORD as int, slot);
        }
        let ghost mid = self.core;
        proof {
            check::lemma_alive_code();
        }
        self.core.publish(Ghost(h), Tracked(perm), Ghost(BlockState::Live), Ghost(self.worker));
        let w = Word::from_ptr(h);
        proof {
            if old(self).consistent() && old(self).settleable() {
                self.lemma_dummy_kept(s1);
                self.core.lemma_frame_chain(mid, s1.core, old(self).core);
            } else {
                self.lemma_published_safe(s1);
            }
            crate::word::lemma_aligned_is_ptr(w.bits_spec());
        }
        w
    }
}

/// 凍結で、検査モードの前置きの数の欄を数えない印 (`UNCOUNTED`) に替えた権限。`q` から `first` の値だけが変わった。
pub(crate) open spec fn marked_uncounted(p: BlockPerm, q: BlockPerm) -> bool {
    &&& p.rc == q.rc
    &&& p.meta == q.meta
    &&& p.slots == q.slots
    &&& p.text == q.text
    &&& p.prefix is Some
    &&& q.prefix is Some
    &&& p.prefix->0.state == q.prefix->0.state
    &&& p.prefix->0.first.ptr() == q.prefix->0.first.ptr()
    &&& p.prefix->0.first.is_init()
    &&& p.prefix->0.first.value() == UNCOUNTED
}

impl<M: Mode> Heap<M> {
    /// 凍結する物体。生存の状態のブロックである。
    closed spec fn frozen_blocks(&self) -> Set<usize> {
        self.core.dom().filter(|h: usize| self.core.state(h) == BlockState::Live)
    }

    /// 凍結の確かめを通ったヒープの、凍結する物体 `h` は、凍結した塊のブロックの条件を満たす。`s1` は前置きの数の欄を
    /// 数えない印に替えた後の中身で、`r` はその権限とページの頭の権限で作った塊の権限である。
    proof fn lemma_frozen_block(&self, s1: Core, r: RegionPerms, h: usize)
        requires
            self.wf(),
            self.core.model@.building is None,
            forall|x: usize| #[trigger] self.live_block(x) ==> self.freezable_block(x),
            r.parent == self.core.env@.region,
            r.depth == match r.parent {
                None => 0,
                Some(p) => p@.depth + 1,
            },
            r.blocks.dom() == self.frozen_blocks(),
            forall|x: usize| #[trigger]
                r.blocks.dom().contains(x) ==> r.blocks[x] == s1.perm(x) && if M::CHECKED {
                    marked_uncounted(s1.perm(x), self.core.perm(x))
                } else {
                    s1.perm(x) == self.core.perm(x)
                },
            forall|x: usize| #[trigger]
                self.core.pages.carved_block(x) ==> {
                    &&& r.headers.contains_key(page_base(x))
                    &&& region_ptr(r.headers, x) == self.core.pages.block_ptr(x)
                    &&& region_cap(r.headers, x, M::CHECKED) == self.core.pages.cap(x)
                },
            r.blocks.dom().contains(h),
        ensures
            r.block_wf(h, M::CHECKED),
    {
        let s0 = self.core;
        let p = r.blocks[h];
        let q = s0.perm(h);
        reveal(Core::building_wf);
        reveal(Core::blocks_wf);
        reveal(Core::edges_wf);
        self.lemma_live_block(h);
        s0.lemma_shape(h);
        assert(self.freezable_block(h));
        if M::CHECKED {
            s0.lemma_code_state(h);
        }
        assert forall|i: int| #[trigger] p_scanned(p, i) implies p_init(p, i) && r.word_ok(
            p_word(p, i),
        ) by {
            assert(s0.scanned(h, i));
            let w = p_word(q, i);
            if M::CHECKED {
                s0.lemma_safe_live_slot(h, i);
            } else {
                s0.lemma_at(h);
                assert(s0.slot_word(q, h, i));
                if w.is_ptr_spec() {
                    assert(s0.edge_wf((h, i)));
                }
            }
            if w.is_ptr_spec() {
                let t = w.bits_spec();
                if s0.dom().contains(t) {
                    s0.pages.lemma_in_use_carved(t);
                    assert(self.frozen_blocks().contains(t));
                    assert(r.blocks.dom().contains(t));
                    assert(r.owner(t) == r);
                } else {
                    // 付けていた塊のブロックは、親の塊のブロックとして読む
                    assert(s0.in_region(t));
                    assert(!r.blocks.dom().contains(t));
                    assert(r.owner(t) == s0.region().owner(t));
                }
            }
        }
    }

    /// 付けている塊を、その子孫の塊 `region` に替える。何も付けていなければ、そのまま付ける。子孫でなければ panic する
    /// (docs/spec/object-model.md の「凍結した領域」)。付けた後、このヒープは塊とその祖先のブロックを指す語を
    /// 受け付ける。
    pub fn attach(&mut self, region: Arc<Frozen<M>>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            old(self).consistent() ==> final(self).consistent(),
            M::CHECKED ==> final(self).words_kept(*old(self)),
            final(self).region_spec() == Some(region),
            final(self).worker_spec() == old(self).worker_spec(),
            old(self).unused() ==> final(self).unused(),
            old(self).settled() ==> final(self).settled(),
    {
        // 塊のブロックが重ならないことは、子の塊を凍結した作り手の確保から出る。鎖でつながらない2つの塊には、それを
        // 示すものがない
        let descends = match &*self.region {
            None => true,
            Some(current) => (*region).descends_from(&**current),
        };
        if !descends {
            not_a_descendant();
        }
        let ghost s0 = self.core;
        proof {
            (*region).lemma_wf();
            let tracked r = (*region).tracked_perms();
            self.core.pages.lemma_pages_apart(r, M::CHECKED);
            assert(self.core == s0);
            let tracked env = (*region).env();
            self.core.env = Tracked(env);
            self.core.lemma_attached(s0);
        }
        // 前の塊は新しい塊の祖先なので、新しい塊の `Arc` の鎖が生かし続ける
        let mut attached = ManuallyDrop::new(Some(region));
        mem::swap(&mut self.region, &mut attached);
        let _ = ManuallyDrop::into_inner(attached);
    }

    /// 作り手のヒープを凍結した塊にする。生きているブロックがどれも rc 0 の不死の物体で、token の箱と `Foreign` の
    /// 物体がないことを、実行時に確かめる (docs/spec/object-model.md の「凍結した領域」)。そうでなければ
    /// `NotImmortal` を返す。検査モードでは、前置きの状態が生存でない箱 (token の箱と空ける途中の物体) も `NotImmortal`
    /// で断り、走査する語が生存でないブロックを指していれば、それが空けたブロックなら `UseAfterFree` を、そうでなければ
    /// `NotImmortal` を返す。誤りなら、作り手のヒープは普通に落ちる。
    pub fn freeze(self) -> (r: Result<Frozen<M>, HeapError>)
        requires
            self.wf(),
            self.safe_settleable(),
            !M::CHECKED ==> self.settleable(),
        ensures
            r matches Ok(f) ==> f.inv(),
    {
        let mut b = self;
        b.settle();
        let ghost settled = b;
        // 凍結した塊のページはほかのスレッドから読まれるだけになるので、先に取り込む
        // (docs/spec/object-model.md の「別のスレッドからの解放」)
        b.reclaim();
        proof {
            b.lemma_reclaimed(settled, Set::empty());
        }
        if M::CHECKED && sink_pushing(b.core.pages.sink()) {
            return Err(HeapError::NotQuiescent);
        }
        let live = b.freezable()?;
        let ghost b0 = b;
        let ghost s0 = b.core;
        // 領域の物体は数えない (docs/spec/object-model.md の「凍結した領域」)。ダミーと同じ印にする
        if M::CHECKED {
            let mut k: usize = 0;
            while k < live.len()
                invariant
                    M::CHECKED,
                    b0.wf(),
                    b0.core == s0,
                    k <= live@.len(),
                    forall|i: int|
                        0 <= i < live@.len() ==> b0.live_block(#[trigger] live@[i]@.addr)
                            && live@[i] == s0.block(live@[i]@.addr),
                    b.core.pages == s0.pages,
                    b.core.env == s0.env,
                    b.core.model == s0.model,
                    b.core.perms@.dom() == s0.perms@.dom(),
                    forall|x: usize| #[trigger]
                        s0.dom().contains(x) ==> b.core.perm(x) == s0.perm(x) || marked_uncounted(
                            b.core.perm(x),
                            s0.perm(x),
                        ),
                    forall|j: int|
                        0 <= j < k ==> marked_uncounted(
                            b.core.perm(#[trigger] live@[j]@.addr),
                            s0.perm(live@[j]@.addr),
                        ),
                decreases live.len() - k,
            {
                let h = live[k];
                proof {
                    b0.lemma_live_block(h@.addr);
                    s0.lemma_shape(h@.addr);
                }
                b.core.prefix_first_put(h, UNCOUNTED);
                k += 1;
            }
        }
        let ghost s1 = b.core;
        proof {
            assert forall|x: usize| #[trigger]
                b0.frozen_blocks().contains(x) implies if M::CHECKED {
                marked_uncounted(s1.perm(x), s0.perm(x))
            } else {
                s1.perm(x) == s0.perm(x)
            } by {
                if M::CHECKED {
                    b0.lemma_live_block(x);
                    let i = choose|i: int| 0 <= i < live@.len() && #[trigger] live@[i]@.addr == x;
                    assert(marked_uncounted(s1.perm(live@[i]@.addr), s0.perm(live@[i]@.addr)));
                }
            }
        }
        // `Heap` は `Drop` を持つので、中身を空の中身と入れ替えてから落とす。落とすときの後始末は、ダミーを持ち不変条件を
        // 満たすヒープを求める
        let mut core = Self::empty_core(b.core.pages.control().clone());
        mem::swap(&mut b.core, &mut core);
        // 作り手が付けていた塊は、新しい塊の親になる。凍結する物体は、その塊とその祖先の物体を指してよい
        let mut parent = ManuallyDrop::new(None);
        mem::swap(&mut b.region, &mut parent);
        let parent = ManuallyDrop::into_inner(parent);
        b.tokens = Vec::new();
        b.put_dummy();
        let ghost frozen = b0.frozen_blocks();
        let tracked blocks = core.perms.borrow_mut().tracked_remove_keys(frozen);
        let tracked env = core.env.get();
        let mut pages = core.pages;
        let Tracked(headers) = pages.take_headers();
        let tracked perms = RegionPerms::new(blocks, headers, env);
        proof {
            assert(perms.blocks.dom() =~= frozen);
            assert forall|h: usize| #[trigger]
                perms.blocks.dom().contains(h) implies perms.block_wf(h, M::CHECKED) by {
                b0.lemma_frozen_block(s1, perms, h);
            }
            // 凍結する物体は作り手のブロックなので、付けていた塊のブロックと重ならない
            if perms.parent is Some {
                let p = perms.parent->0;
                assert forall|h: usize| #[trigger] perms.blocks.dom().contains(h) implies !p@.has(
                    h,
                ) by {
                    assert(s0.dom().contains(h));
                    assert(!s0.region_has(h));
                }
            }
        }
        Ok(Frozen::new(pages, parent, Tracked(perms)))
    }
}

} // verus!

/// 語の数の計算が桁あふれしたときの panic の文言。
pub(crate) const TOO_LARGE: &str = "an object of more words than the address space holds";

impl<M: Mode> Default for Heap<M> {
    fn default() -> Heap<M> {
        Heap::new()
    }
}

// `Heap` は worker ごとに1つ持ち、worker のスレッドに移せる。`Sync` にはしない (docs/spec/object-model.md の「語」)
unsafe impl<M: Mode> Send for Heap<M> {}

verus! {

impl<M: Mode> Heap<M> {
    pub closed spec fn lin_of(&self, w: Word) -> bool {
        self.core.lin(w.bits_spec())
    }

    pub closed spec fn rc_value(&self, w: Word) -> i32 {
        self.core.rc_of(w.bits_spec())
    }

    /// rc が正の物体の持ち主は、今の worker である。
    pub closed spec fn owned(&self, w: Word) -> bool {
        w.is_ptr_spec() && self.core.rc_of(w.bits_spec()) > 0
            ==> self.core.model@.owner[w.bits_spec()] == self.worker
    }

    /// `old` の生きている物体のうち、不死か外の参照を持ち続けるものは、同じ中身で生きている。外の参照の数は `w` だけ
    /// `delta` 変わる。
    pub closed spec fn evolved(&self, old: Heap<M>, w: Word, delta: int) -> bool {
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
        &&& self.core.evolved(
            old.core.settled_view(),
            w.bits_spec(),
            if w.is_ptr_spec() {
                delta
            } else {
                0
            },
        )
    }

    /// `w` の物体はデータで、tag が `tag`、走査する語の数が `n` である。
    pub closed spec fn layout_of(&self, w: Word, tag: u16, n: int) -> bool {
        let h = w.bits_spec();
        &&& self.core.kind(h) == Kind::Data
        &&& bits_tag(self.core.meta_bits(h)) == tag
        &&& self.core.count(h) == n
    }

    /// `w` の参照を手放し、残すフィールドの参照を1つずつ呼ぶ側に渡した後の状態。
    pub closed spec fn handed_over(&self, old: Heap<M>, w: Word, keep: Seq<bool>) -> bool {
        let v = old.core.settled_view();
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
        &&& self.core.evolved_by(v, handover(v.kept_out(w.bits_spec(), keep), w.bits_spec()))
    }

    /// `dup` の後の状態。`w` の物体の rc と数だけが動く。
    pub closed spec fn bumped(&self, old: Heap<M>, w: Word) -> bool {
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
        &&& self.tokens == old.tokens
        &&& self.core.bumped(old.core.settled_view(), w.bits_spec())
    }

    /// ダミーの物体は不死なので、`evolved` の後も同じ形で生きている。
    proof fn lemma_dummy_evolved(&self, old: Heap<M>, w: usize, delta: int)
        requires
            old.dummy_wf(),
            self.dummy == old.dummy,
            self.region == old.region,
            self.core.evolved(old.core.settled_view(), w, delta),
        ensures
            self.dummy_wf(),
    {
        reveal(Core::building_wf);
        let v = old.core.settled_view();
        let d = old.dummy.bits_spec();
        assert(old.core.dom().contains(d));
        assert(v.dom().contains(d));
        assert(v.state(d) == BlockState::Live);
        assert(v.rc_of(d) == 0);
    }

    /// ダミーの物体は不死なので、`evolved_by` の後も同じ形で生きている。
    proof fn lemma_dummy_by(&self, old: Heap<M>, d: spec_fn(usize) -> int)
        requires
            old.dummy_wf(),
            self.dummy == old.dummy,
            self.region == old.region,
            self.core.evolved_by(old.core.settled_view(), d),
        ensures
            self.dummy_wf(),
    {
        reveal(Core::building_wf);
        let v = old.core.settled_view();
        let dd = old.dummy.bits_spec();
        assert(old.core.dom().contains(dd));
        assert(v.dom().contains(dd));
        assert(v.state(dd) == BlockState::Live);
        assert(v.settled_state(dd) == BlockState::Live);
        assert(v.rc_of(dd) == 0);
    }

    /// 構築中の物体を生きている物体にしただけなら、`evolved` を満たす。
    proof fn lemma_evolved_refl(&self, old: Heap<M>, w: Word, delta: int)
        requires
            self.core.frame(old.core),
            self.core.model@.building is None,
            self.dummy == old.dummy,
            self.region == old.region,
            self.worker == old.worker,
            !w.is_ptr_spec(),
        ensures
            self.evolved(old, w, delta),
    {
        self.core.lemma_evolved_self(w.bits_spec());
        self.core.lemma_frame_evolved(self.core, old.core, w.bits_spec(), 0);
    }

    /// `settle` の後の `mid` から `evolved` なら、`settle` の前からも `evolved` である。
    proof fn lemma_evolved_settled(&self, old: Heap<M>, mid: Heap<M>, w: Word, delta: int)
        requires
            mid.core.frame(old.core),
            mid.core.model@.building is None,
            mid.dummy == old.dummy,
            mid.region == old.region,
            mid.worker == old.worker,
            self.evolved(mid, w, delta),
        ensures
            self.evolved(old, w, delta),
    {
        self.core.lemma_frame_evolved(
            mid.core,
            old.core,
            w.bits_spec(),
            if w.is_ptr_spec() {
                delta
            } else {
                0
            },
        );
    }

    /// 数を1つ動かした後。`s0` は `settle` の後の状態である。
    proof fn lemma_after_step(&self, old: Heap<M>, s0: Core, h: usize, w: Word, delta: int)
        requires
            self.building_tied(),
            self.tokens@ == self.core.model@.tokens,
            old.dummy_wf(),
            old.region_tied(),
            s0.frame(old.core),
            self.dummy == old.dummy,
            self.region == old.region,
            self.worker == old.worker,
            self.core.full(),
            M::CHECKED ==> self.core.safe_wf(),
            self.core.checked() == M::CHECKED,
            self.core.quiet(),
            self.core.evolved(s0, h, delta),
            w.is_ptr_spec(),
            w.bits_spec() == h,
        ensures
            self.wf(),
            self.consistent(),
            self.evolved(old, w, delta),
    {
        self.core.lemma_frame_evolved(s0, old.core, h, delta);
        self.lemma_dummy_evolved(old, h, delta);
    }

    /// 不死の物体の数を替えても、ヒープの不変条件は保たれる。
    proof fn lemma_recounted_heap(&self, old: Heap<M>)
        requires
            self.building_tied(),
            self.tokens@ == self.core.model@.tokens,
            old.wf(),
            self.core.recounted(old.core),
            self.dummy == old.dummy,
            self.region == old.region,
            M::CHECKED,
        ensures
            self.wf(),
            old.consistent() ==> self.consistent(),
    {
        if old.consistent() {
            self.core.lemma_recounted(old.core);
            assert(old.core.dom().contains(self.dummy.bits_spec()));
        }
        self.core.lemma_recounted_values(old.core);
        self.core.lemma_safe_values(old.core);
    }

    /// `dup` の後に不死の物体 `w` の数を増やしても、`dup` の後の状態のままである。
    proof fn lemma_recounted_dup(&self, mid: Heap<M>, old: Heap<M>, w: Word)
        requires
            self.building_tied(),
            M::CHECKED,
            self.tokens == mid.tokens,
            self.tokens@ == self.core.model@.tokens,
            mid.wf(),
            mid.consistent(),
            mid.evolved(old, w, 1),
            mid.bumped(old, w),
            old.core.model@.building is None,
            old.core.dom().contains(w.bits_spec()),
            old.core.rc_of(w.bits_spec()) == 0,
            w.is_ptr_spec(),
            self.core.recounted(mid.core),
            forall|b: usize|
                b != w.bits_spec() ==> #[trigger] self.core.perms@[b] == mid.core.perms@[b],
            self.dummy == mid.dummy,
            self.region == mid.region,
            self.worker == mid.worker,
        ensures
            self.wf(),
            self.consistent(),
            self.evolved(old, w, 1),
            self.bumped(old, w),
    {
        let h = w.bits_spec();
        self.lemma_recounted_heap(mid);
        self.core.lemma_recounted_evolved(mid.core, old.core.settled_view(), h, 1);
        assert(mid.core.dom().contains(h));
    }

    /// 最後の参照を手放して解放の連鎖を走らせた後。`s1` は `h` を空ける途中にした状態である。
    proof fn lemma_after_chain(&self, old: Heap<M>, s0: Core, s1: Core, h: usize, w: Word)
        requires
            self.building_tied(),
            self.tokens@ == self.core.model@.tokens,
            old.dummy_wf(),
            old.region_tied(),
            s0.frame(old.core),
            s1.evolved(s0, h, -1),
            self.dummy == old.dummy,
            self.region == old.region,
            self.worker == old.worker,
            self.core.full(),
            M::CHECKED ==> self.core.safe_wf(),
            self.core.checked() == M::CHECKED,
            self.core.quiet(),
            self.core.evolved(s1, 0, 0),
            w.is_ptr_spec(),
            w.bits_spec() == h,
        ensures
            self.wf(),
            self.consistent(),
            self.evolved(old, w, -1),
    {
        self.core.lemma_evolved_trans(s1, s0, h, -1, 0);
        self.lemma_after_step(old, s0, h, w, -1);
    }

    /// 語 `w` のヘッダ。`w` はこのヒープのブロックを指す。
    #[inline]
    fn header_of(&self, w: Word) -> (h: *mut Header)
        requires
            self.core.sound(),
            self.core.word_ok(w),
            w.is_ptr_spec(),
        ensures
            h@.addr == w.bits_spec(),
            h == self.core.block(h@.addr),
    {
        let h = w.as_ptr();
        proof {
            self.core.lemma_shape(h@.addr);
            vstd::raw_ptr::ptrs_mut_eq_sized(h);
            vstd::raw_ptr::ptrs_mut_eq_sized(self.core.block(h@.addr));
        }
        h
    }

    /// 検査モードの `dup` の確かめだけを、状態を変えずに行う。基本操作は、状態を変える前にすべてを確かめる
    /// (docs/spec/object-model.md の「検査モードの約束」) ので、`dup` が2つ続くときに使う。速いモードでは何もしない。
    pub(crate) fn dup_check(&self, w: Word) -> (r: Result<(), HeapError>)
        requires
            self.wf(),
            self.word_in(w),
        ensures
            M::CHECKED && r is Ok ==> self.dup_passes(w),
            self.dup_ok(w) ==> r is Ok,
    {
        if !M::CHECKED || !w.is_ptr() {
            return Ok(());
        }
        let h = self.header_of(w);
        proof {
            self.lemma_checks_pass(w);
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
            reveal(Core::building_wf);
        }
        self.checked_dup(h)?;
        Ok(())
    }

    /// # Safety
    /// `w`は即値か、このヒープか付けた塊か同じ`Control`のほかのヒープのページの生きている物体を指し、呼ぶ側が参照を
    /// 持っているか、生きている持ち主から借りている。ほかのヒープのページの物体は、共有の物体か、数えない不死の物体か、
    /// 持ち主が今のworkerの局所の物体である (docs/spec/object-model.mdの「核の操作」)。物体は`lin`ビットを持たない。
    /// rcが正なら、持ち主は今のworkerである。
    ///
    /// 共有の数を動かすので、呼ぶ側は`Heap`の文書にある同時に使うヒープの数の条件も守る。
    #[inline]
    pub unsafe fn dup(&mut self, w: Word) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            old(self).word_in(w),
            !M::CHECKED ==> old(self).dup_ok(w),
        ensures
            final(self).wf(),
            final(self).values_moved(*old(self)),
            final(self).same_tokens(*old(self)),
            r is Err ==> *final(self) == old(self).settled_heap(),
            !M::CHECKED ==> r is Ok,
            old(self).dup_ok(w) ==> r is Ok && final(self).consistent() && final(self).evolved(
                *old(self),
                w,
                1,
            ) && final(self).bumped(*old(self), w),
            M::CHECKED ==> final(self).words_kept(*old(self)),
            final(self).settled(),
            final(self).kept_live(*old(self)),
            M::CHECKED && old(self).dup_passes(w) ==> r is Ok,
            M::CHECKED && r is Ok ==> forall|v: Word| #[trigger]
                old(self).dup_passes(v) ==> final(self).dup_passes(v),
    {
        let ghost c = self.dup_ok(w);
        proof {
            self.core.lemma_kept_live_settled();
        }
        self.settle();
        if !w.is_ptr() {
            proof {
                assert forall|v: Word| #[trigger] old(self).dup_passes(v) implies self.dup_passes(
                    v,
                ) by {}
                self.core.lemma_values_refl();
                if c {
                    self.lemma_evolved_refl(*old(self), w, 1);
                    if self.core.dom().contains(w.bits_spec()) {
                        self.core.lemma_at(w.bits_spec());
                        crate::word::lemma_aligned_is_ptr(w.bits_spec());
                    }
                }
            }
            return Ok(());
        }
        let h = self.header_of(w);
        // 局所の速い道だけを呼ぶ側に展開し、`Result` の分岐を消す (docs/spec/object-model.md の「核の操作」)。検査モードは
        // rc より先に前置きを読むので、いつも遅い道に進む
        if !M::CHECKED {
            let n = self.core.rc_get(h);
            if let DupStep::Store(m) = rc::dup_step(n) {
                let ghost s0 = self.core;
                proof {
                    // rc が 0 でない物体は、このヒープの物体である
                    if !s0.dom().contains(h@.addr) {
                        s0.lemma_region_at(h@.addr);
                    }
                    s0.lemma_at(h@.addr);
                }
                self.core.rc_put(h, m);
                let ghost mid = self.core;
                self.core.count_ghost(
                    Ghost(s0),
                    Ghost(h@.addr),
                    Ghost(true),
                    Ghost(None),
                    Ghost(true),
                    Ghost(false),
                );
                proof {
                    self.lemma_after_step(*old(self), s0, h@.addr, w, 1);
                    self.core.lemma_values_rc(mid, s0, h@.addr);
                    self.core.lemma_kept_live_at(s0, h@.addr);
                    self.core.lemma_kept_live_trans(s0, old(self).core);
                }
                return Ok(());
            }
        }
        let ghost mid = *self;
        proof {
            if c {
                self.core.lemma_readable(w);
            }
        }
        let r = self.dup_slow(h, Ghost(w), Ghost(c));
        proof {
            if c {
                self.lemma_evolved_settled(*old(self), mid, w, 1);
            }
            self.core.lemma_kept_live_trans(mid.core, old(self).core);
            // `settle` は構築中の物体を生きている物体にするだけなので、確かめの結果を変えない
            assert forall|v: Word| #[trigger] old(self).dup_passes(v) implies mid.dup_passes(
                v,
            ) by {}
        }
        r
    }

    /// モデルが合っていた (`dup_ok`) ヒープ`pre`で、`audit_dup`が`w`に`Ok`を返して残したヒープである。
    /// 検査モードの不死の物体なら、監査が`dup`の全部を済ませている。ほかは、構築中の物体を生きている物体に
    /// しただけで、数はまだ書き換えていない。`dup_body`は、この状態から、`dup`が`pre`から進む状態に進む。
    pub closed spec fn dup_halfway(&self, pre: Heap<M>, w: Word) -> bool {
        &&& self.dummy == pre.dummy
        &&& self.region == pre.region
        &&& self.worker == pre.worker
        &&& self.tokens == pre.tokens
        &&& self.consistent()
        &&& if M::CHECKED && w.is_ptr_spec() && pre.rc_value(w) == 0 {
            &&& self.rc_value(w) == 0
            &&& self.evolved(pre, w, 1)
            &&& self.bumped(pre, w)
        } else {
            &&& self.dup_ok(w)
            &&& self.core == pre.core.settled_view()
        }
    }

    /// `dup`の監査 (docs/spec/object-model.mdの「核の操作」)。構築中の物体を生きている物体にし、
    /// 検査モードでは`w`そのものに対する`dup`の確かめを全部行って`rc_increments`を数える。
    /// 不死の物体では外に出ている参照の数も増やし、これが`dup`のその物体への仕事のすべてである。
    /// 速いモードでは生きている物体にするだけである。
    ///
    /// # Safety
    /// `dup`と同じ。
    pub unsafe fn audit_dup(&mut self, w: Word) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            old(self).word_in(w),
            !M::CHECKED ==> old(self).settleable(),
        ensures
            final(self).wf(),
            final(self).settled(),
            final(self).values_moved(*old(self)),
            final(self).same_tokens(*old(self)),
            final(self).kept_live(*old(self)),
            M::CHECKED ==> final(self).words_kept(*old(self)),
            r is Err ==> *final(self) == old(self).settled_heap(),
            !M::CHECKED ==> r is Ok && *final(self) == old(self).settled_heap(),
            M::CHECKED ==> (r is Ok <==> old(self).dup_passes(w)),
            M::CHECKED && r is Ok ==> final(self).dup_passes(w),
            old(self).dup_ok(w) ==> r is Ok && final(self).dup_halfway(*old(self), w),
    {
        let ghost c = self.dup_ok(w);
        proof {
            self.core.lemma_kept_live_settled();
        }
        self.settle();
        proof {
            self.core.lemma_values_refl();
        }
        if !M::CHECKED || !w.is_ptr() {
            return Ok(());
        }
        let h = self.header_of(w);
        let ghost mid = *self;
        proof {
            if c {
                self.core.lemma_readable(w);
            }
        }
        let counted = self.dup_audit(h, Ghost(w), Ghost(c))?;
        if counted {
            self.stats.rc_increments = self.stats.rc_increments.wrapping_add(1);
        }
        proof {
            self.core.lemma_kept_live_trans(mid.core, old(self).core);
            if c && mid.core.rc_of(h@.addr) == 0 {
                self.lemma_evolved_settled(*old(self), mid, w, 1);
            }
        }
        Ok(())
    }

    /// `audit_dup`の後の`dup`の本体。rcを動かす段だけを行い、確かめも数え上げもしない。
    /// 検査モードの不死の物体は、監査が済ませたので触れない。速いモードでは`dup`そのものである。
    ///
    /// # Safety
    /// `dup`と同じ。検査モードでは、呼ぶ側が直前に`w`で`audit_dup`を呼んで`Ok`を得ていて、
    /// その後にヒープの操作を挟んでいない。
    pub unsafe fn dup_body(&mut self, w: Word) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            old(self).word_in(w),
            M::CHECKED ==> old(self).settled() && old(self).dup_passes(w),
            !M::CHECKED ==> old(self).dup_ok(w),
        ensures
            final(self).wf(),
            r is Ok,
            final(self).settled(),
            final(self).same_tokens(*old(self)),
            final(self).kept_live(*old(self)),
            M::CHECKED ==> final(self).words_kept(*old(self)),
            M::CHECKED ==> final(self).dup_passes(w),
            M::CHECKED && !(w.is_ptr_spec() && old(self).rc_value(w) != 0) ==> *final(self) == *old(
                self,
            ),
            forall|pre: Heap<M>| #[trigger]
                old(self).dup_halfway(pre, w) ==> final(self).consistent() && final(self).evolved(
                    pre,
                    w,
                    1,
                ) && final(self).bumped(pre, w),
    {
        let ghost c = self.dup_ok(w);
        if !M::CHECKED {
            return unsafe { self.dup(w) };
        }
        proof {
            self.core.lemma_values_refl();
            self.core.lemma_kept_live_refl();
        }
        if !w.is_ptr() {
            proof {
                self.core.lemma_evolved_self(w.bits_spec());
                if c && self.core.dom().contains(w.bits_spec()) {
                    self.core.lemma_at(w.bits_spec());
                    crate::word::lemma_aligned_is_ptr(w.bits_spec());
                }
            }
            return Ok(());
        }
        let h = self.header_of(w);
        proof {
            if c {
                self.core.lemma_readable(w);
            }
        }
        self.dup_step(h, Ghost(w), Ghost(c));
        Ok(())
    }

    /// `dup` の遅い道。共有、不死、張り付いた数と、検査モードの仕事を受け持つ。
    #[cold]
    #[inline(never)]
    fn dup_slow(&mut self, h: *mut Header, Ghost(w): Ghost<Word>, Ghost(c): Ghost<bool>) -> (r:
        Result<(), HeapError>)
        requires
            old(self).word_in(w),
            w.is_ptr_spec() && w.bits_spec() == h@.addr,
            old(self).wf(),
            old(self).core.model@.building is None,
            old(self).core.has(h@.addr),
            h == old(self).core.block(h@.addr),
            !M::CHECKED ==> c,
            c ==> old(self).consistent() && old(self).core.state(h@.addr) == BlockState::Live
                && !old(self).core.lin(h@.addr) && old(self).owned(w),
        ensures
            r is Err ==> *final(self) == *old(self),
            final(self).core.values_changed(old(self).core),
            final(self).dummy == old(self).dummy,
            final(self).region == old(self).region,
            final(self).worker == old(self).worker,
            final(self).wf(),
            final(self).same_tokens(*old(self)),
            !M::CHECKED ==> r is Ok,
            c ==> r is Ok && final(self).consistent() && final(self).evolved(*old(self), w, 1)
                && final(self).bumped(*old(self), w),
            final(self).core.kept_live(old(self).core),
            M::CHECKED && old(self).dup_passes(w) ==> r is Ok,
            M::CHECKED && r is Ok ==> forall|v: Word| #[trigger]
                old(self).dup_passes(v) ==> final(self).dup_passes(v),
    {
        proof {
            self.core.lemma_values_refl();
            self.core.lemma_kept_live_refl();
        }
        let counted = self.dup_audit(h, Ghost(w), Ghost(c))?;
        self.dup_step(h, Ghost(w), Ghost(c));
        if counted {
            self.stats.rc_increments = self.stats.rc_increments.wrapping_add(1);
        }
        Ok(())
    }

    /// `dup`の監査。検査モードの確かめと、不死の物体 (rcが0) では操作の全部を行う。
    #[inline(always)]
    fn dup_audit(&mut self, h: *mut Header, Ghost(w): Ghost<Word>, Ghost(c): Ghost<bool>) -> (r:
        Result<bool, HeapError>)
        requires
            old(self).word_in(w),
            w.is_ptr_spec() && w.bits_spec() == h@.addr,
            old(self).wf(),
            old(self).core.model@.building is None,
            old(self).core.has(h@.addr),
            h == old(self).core.block(h@.addr),
            !M::CHECKED ==> c,
            c ==> old(self).consistent() && old(self).core.state(h@.addr) == BlockState::Live
                && !old(self).core.lin(h@.addr) && old(self).owned(w),
        ensures
            r is Err ==> *final(self) == *old(self),
            !M::CHECKED ==> r == Ok::<bool, HeapError>(false),
            c ==> r is Ok,
            M::CHECKED && old(self).dup_passes(w) ==> r is Ok,
            M::CHECKED && r is Ok ==> old(self).dup_passes(w) && old(self).core.perm(
                h@.addr,
            ).prefix is Some,
            !(M::CHECKED && old(self).core.rc_of(h@.addr) == 0) ==> *final(self) == *old(self),
            final(self).stats == old(self).stats,
            final(self).core.rc_of(h@.addr) == old(self).core.rc_of(h@.addr),
            M::CHECKED && old(self).core.rc_of(h@.addr) == 0 && r is Ok ==> {
                &&& final(self).core.values_changed(old(self).core)
                &&& final(self).dummy == old(self).dummy
                &&& final(self).region == old(self).region
                &&& final(self).worker == old(self).worker
                &&& final(self).wf()
                &&& final(self).same_tokens(*old(self))
                &&& (c ==> final(self).consistent() && final(self).evolved(*old(self), w, 1)
                    && final(self).bumped(*old(self), w))
                &&& final(self).core.kept_live(old(self).core)
                &&& forall|v: Word| #[trigger] old(self).dup_passes(v) ==> final(self).dup_passes(v)
            },
    {
        proof {
            self.lemma_checks_pass(w);
            self.core.lemma_values_refl();
            self.core.lemma_kept_live_refl();
            reveal(Core::building_wf);
        }
        let counted = self.checked_dup(h)?;
        if !M::CHECKED {
            return Ok(false);
        }
        let n = self.core.rc_get(h);
        if n != 0 {
            return Ok(counted);
        }
        let ghost s0 = self.core;
        proof {
            s0.lemma_shape(h@.addr);
            if c {
                if s0.dom().contains(h@.addr) {
                    s0.lemma_at(h@.addr);
                }
                s0.lemma_frame_refl();
            }
            assert(s0.state(h@.addr) == BlockState::Live);
            s0.lemma_code_state(h@.addr);
            if !s0.dom().contains(h@.addr) {
                s0.lemma_region_at(h@.addr);
            }
        }
        let ghost mid = self.core;
        self.core.count_ghost(
            Ghost(s0),
            Ghost(h@.addr),
            Ghost(true),
            Ghost(None),
            Ghost(c),
            Ghost(false),
        );
        proof {
            self.core.lemma_values_rc(mid, s0, h@.addr);
            self.core.lemma_kept_live_at(s0, h@.addr);
            assert forall|v: Word| #[trigger] old(self).dup_passes(v) implies self.dup_passes(
                v,
            ) by {
                let b = v.bits_spec();
                if v.is_ptr_spec() && s0.dom().contains(b) && b != h@.addr {
                    assert(self.core.perms@[b] == s0.perms@[b]);
                }
            }
            if c {
                self.lemma_after_step(*old(self), s0, h@.addr, w, 1);
            } else {
                self.lemma_published_safe(*old(self));
            }
        }
        if counted {
            let ghost mid = *self;
            self.count_immortal(h, true);
            proof {
                assert forall|v: Word| #[trigger] mid.dup_passes(v) implies self.dup_passes(v) by {
                    let b = v.bits_spec();
                    if v.is_ptr_spec() && mid.core.dom().contains(b) {
                        assert(mid.core.dom().contains(b));
                    }
                }
                self.core.lemma_recounted_values(mid.core);
                self.core.lemma_values_trans(mid.core, s0);
                self.core.lemma_kept_live_recounted(mid.core);
                self.core.lemma_kept_live_trans(mid.core, s0);
                self.lemma_recounted_heap(mid);
                if c {
                    self.lemma_recounted_dup(mid, *old(self), w);
                }
            }
        }
        Ok(counted)
    }

    /// `dup`の本体。rcを動かす段である。検査モードの不死の物体は、監査が済ませている。
    #[inline(always)]
    fn dup_step(&mut self, h: *mut Header, Ghost(w): Ghost<Word>, Ghost(c): Ghost<bool>)
        requires
            old(self).word_in(w),
            w.is_ptr_spec() && w.bits_spec() == h@.addr,
            old(self).wf(),
            old(self).core.model@.building is None,
            old(self).core.has(h@.addr),
            h == old(self).core.block(h@.addr),
            !M::CHECKED ==> c,
            c ==> old(self).consistent() && old(self).core.state(h@.addr) == BlockState::Live
                && !old(self).core.lin(h@.addr) && old(self).owned(w),
            M::CHECKED ==> old(self).dup_passes(w),
        ensures
            M::CHECKED && old(self).core.rc_of(h@.addr) == 0 ==> *final(self) == *old(self),
            final(self).stats == old(self).stats,
            !(M::CHECKED && old(self).core.rc_of(h@.addr) == 0) ==> {
                &&& final(self).core.values_changed(old(self).core)
                &&& final(self).dummy == old(self).dummy
                &&& final(self).region == old(self).region
                &&& final(self).worker == old(self).worker
                &&& final(self).wf()
                &&& final(self).same_tokens(*old(self))
                &&& (c ==> final(self).consistent() && final(self).evolved(*old(self), w, 1)
                    && final(self).bumped(*old(self), w))
                &&& final(self).core.kept_live(old(self).core)
                &&& forall|v: Word| #[trigger] old(self).dup_passes(v) ==> final(self).dup_passes(v)
            },
    {
        let n = self.core.rc_get(h);
        if M::CHECKED && n == 0 {
            return;
        }
        let ghost s0 = self.core;
        proof {
            self.lemma_checks_pass(w);
            self.core.lemma_values_refl();
            self.core.lemma_kept_live_refl();
            s0.lemma_shape(h@.addr);
            if c {
                if s0.dom().contains(h@.addr) {
                    s0.lemma_at(h@.addr);
                }
                s0.lemma_frame_refl();
            }
            if M::CHECKED {
                reveal(Core::building_wf);
                assert(s0.state(h@.addr) == BlockState::Live);
                s0.lemma_code_state(h@.addr);
            }
            if !s0.dom().contains(h@.addr) {
                // 塊の物体はrcが0なので、書き込む道に進むのはこのヒープの物体だけである
                s0.lemma_region_at(h@.addr);
            }
        }
        match rc::dup_step(n) {
            DupStep::Store(m) => self.core.rc_put(h, m),
            DupStep::Shared => self.core.rc_up_shared(h),
            DupStep::Skip => {},
        }
        let ghost mid = self.core;
        self.core.count_ghost(
            Ghost(s0),
            Ghost(h@.addr),
            Ghost(true),
            Ghost(None),
            Ghost(c),
            Ghost(false),
        );
        proof {
            self.core.lemma_values_rc(mid, s0, h@.addr);
            self.core.lemma_kept_live_at(s0, h@.addr);
            // rcを動かしても、rcが正の物体の前置き (持ち主) は変わらない
            assert forall|v: Word| #[trigger] old(self).dup_passes(v) implies self.dup_passes(
                v,
            ) by {
                let b = v.bits_spec();
                if v.is_ptr_spec() && s0.dom().contains(b) && b != h@.addr {
                    assert(self.core.perms@[b] == s0.perms@[b]);
                }
            }
            if c {
                self.lemma_after_step(*old(self), s0, h@.addr, w, 1);
            } else {
                self.lemma_published_safe(*old(self));
            }
        }
    }

    /// 参照を1つ手放す。LIR の `decref` と `drop` は、どちらもこれで実行する (docs/spec/object-model.md の「核の操作」)。
    ///
    /// # Safety
    /// `w`は即値か、このヒープか付けた塊か同じ`Control`のほかのヒープのページの生きている物体を指し、呼ぶ側がその参照を
    /// 1つ持っている。ほかのヒープのページの物体は、共有の物体か、数えない不死の物体か、持ち主が今のworkerの局所の
    /// 物体である (docs/spec/object-model.mdの「核の操作」)。不死の物体なら、その参照は`acquire_immortal`か`dup`で
    /// 作ったものである。共有の物体は`lin`ビットを持たない。rcが正なら、持ち主は今のworkerである。
    ///
    /// 共有の数を動かすので、呼ぶ側は`Heap`の文書にある同時に使うヒープの数の条件も守る。
    #[inline]
    pub unsafe fn decref(&mut self, w: Word) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            old(self).word_in(w),
            !M::CHECKED ==> old(self).decref_ok(w),
        ensures
            final(self).wf(),
            final(self).same_tokens(*old(self)),
            !M::CHECKED ==> r is Ok,
            old(self).decref_ok(w) ==> r is Ok || chain_err(r),
            old(self).decref_ok(w) && r is Ok ==> final(self).consistent() && final(self).evolved(
                *old(self),
                w,
                -1,
            ),
            !w.is_ptr_spec() ==> r is Ok && *final(self) == old(self).settled_heap(),
            final(self).kept_live(*old(self)),
            M::CHECKED ==> final(self).words_kept(*old(self)),
            final(self).settled(),
    {
        let ghost c = self.decref_ok(w);
        proof {
            self.core.lemma_kept_live_settled();
        }
        self.settle();
        if !w.is_ptr() {
            proof {
                if c {
                    self.lemma_evolved_refl(*old(self), w, -1);
                }
            }
            return Ok(());
        }
        let h = self.header_of(w);
        // `dup`と同じく、局所の数を減らすだけの道を呼ぶ側に展開する。一意な物体を空けることはよく起きるので、
        // 遅い道に入れず、ここから解放の連鎖を直に呼ぶ (docs/implementation/benchmarks.mdの「`decref`が一意な物体を空ける道」)
        if !M::CHECKED {
            let n = self.core.rc_get(h);
            match rc::decref_step(n) {
                DecrefStep::Store(m) => {
                    let ghost s0 = self.core;
                    proof {
                        // rc が 0 でない物体は、このヒープの物体である
                        if !s0.dom().contains(h@.addr) {
                            s0.lemma_region_at(h@.addr);
                        }
                        s0.lemma_at(h@.addr);
                    }
                    self.core.rc_put(h, m);
                    self.core.count_ghost(
                        Ghost(s0),
                        Ghost(h@.addr),
                        Ghost(false),
                        Ghost(None),
                        Ghost(true),
                        Ghost(s0.last_by_model(h@.addr, false)),
                    );
                    proof {
                        self.lemma_after_step(*old(self), s0, h@.addr, w, -1);
                        self.core.lemma_kept_live_at(s0, h@.addr);
                        self.core.lemma_kept_live_trans(s0, old(self).core);
                    }
                    return Ok(());
                },
                DecrefStep::Free => {
                    let ghost s0 = self.core;
                    proof {
                        // rc が 0 でない物体は、このヒープの物体である
                        if !s0.dom().contains(h@.addr) {
                            s0.lemma_region_at(h@.addr);
                        }
                        s0.lemma_at(h@.addr);
                    }
                    self.core.count_ghost(
                        Ghost(s0),
                        Ghost(h@.addr),
                        Ghost(false),
                        Ghost(None),
                        Ghost(true),
                        Ghost(s0.last_by_model(h@.addr, false)),
                    );
                    let ghost s1 = self.core;
                    proof {
                        s1.lemma_kept_live_at(s0, h@.addr);
                        s1.lemma_kept_live_trans(s0, old(self).core);
                    }
                    let r = self.free_chain(h, Ghost(true));
                    proof {
                        if r is Ok {
                            self.lemma_after_chain(*old(self), s0, s1, h@.addr, w);
                        }
                        self.core.lemma_kept_live_trans(s1, old(self).core);
                    }
                    return r;
                },
                DecrefStep::Shared | DecrefStep::Skip => {},
            }
        }
        let ghost mid = *self;
        proof {
            if c {
                self.core.lemma_readable(w);
            }
        }
        let r = self.decref_slow(h, Ghost(w), Ghost(c));
        proof {
            if c && r is Ok {
                self.lemma_evolved_settled(*old(self), mid, w, -1);
            }
            self.core.lemma_kept_live_trans(mid.core, old(self).core);
        }
        r
    }

    /// `decref` の遅い道。共有、不死、張り付いた数と、検査モードの仕事 (検査モードの解放の連鎖を含む) を受け持つ。
    #[cold]
    #[inline(never)]
    fn decref_slow(&mut self, h: *mut Header, Ghost(w): Ghost<Word>, Ghost(c): Ghost<bool>) -> (r:
        Result<(), HeapError>)
        requires
            w.is_ptr_spec() && w.bits_spec() == h@.addr,
            old(self).wf(),
            old(self).core.model@.building is None,
            old(self).core.has(h@.addr),
            h == old(self).core.block(h@.addr),
            !M::CHECKED ==> c,
            c ==> old(self).consistent() && old(self).core.state(h@.addr) == BlockState::Live && (
            old(self).core.rc_of(h@.addr) != 0 ==> old(self).core.ext(h@.addr) >= 1),
        ensures
            final(self).wf(),
            final(self).same_tokens(*old(self)),
            !M::CHECKED ==> r is Ok,
            c ==> r is Ok || chain_err(r),
            c && r is Ok ==> final(self).consistent() && final(self).evolved(*old(self), w, -1),
            final(self).kept_live(*old(self)),
            M::CHECKED ==> final(self).words_kept(*old(self)),
            final(self).core.model@.building is None,
    {
        let ghost s0 = self.core;
        proof {
            if c {
                s0.lemma_frame_refl();
            }
        }
        let last = self.release_ref(h, Ghost(None), Ghost(c))?;
        if last {
            let ghost s1 = self.core;
            let r = self.free_chain(h, Ghost(c));
            proof {
                self.core.lemma_kept_live_trans(s1, s0);
                if M::CHECKED {
                    self.core.lemma_same_words(s1);
                }
                if c && r is Ok {
                    self.lemma_after_chain(*old(self), s0, s1, h@.addr, w);
                }
                if M::CHECKED {
                    self.lemma_safe_frame(*old(self));
                }
            }
            r
        } else {
            proof {
                if c {
                    self.lemma_after_step(*old(self), s0, h@.addr, w, -1);
                }
                if M::CHECKED {
                    self.lemma_safe_frame(*old(self));
                }
            }
            Ok(())
        }
    }

    /// モデルが合っていた (`decref_ok`) ヒープ`pre`で、`audit_decref`が`w`に`Ok`を返して残したヒープである。
    /// 形は`dup_halfway`と同じである。`decref_body`は、この状態から、`decref`が`pre`から進む状態に進む。
    pub closed spec fn decref_halfway(&self, pre: Heap<M>, w: Word) -> bool {
        &&& self.dummy == pre.dummy
        &&& self.region == pre.region
        &&& self.worker == pre.worker
        &&& self.consistent()
        &&& if M::CHECKED && w.is_ptr_spec() && pre.rc_value(w) == 0 {
            &&& self.rc_value(w) == 0
            &&& self.evolved(pre, w, -1)
        } else {
            &&& self.decref_ok(w)
            &&& self.core == pre.core.settled_view()
        }
    }

    /// 検査モードの`audit_decref`の確かめが通る。構築中の物体を生きている物体にした後で、`w`の物体は生きていて、
    /// 不死なら外に出ている参照が残り、共有なら`lin`ビットを持たず、局所なら持ち主が今のworkerである。
    /// `decref`が`w`そのものに行う確かめと同じである。
    pub closed spec fn audit_decref_passes(&self, w: Word) -> bool {
        let h = w.bits_spec();
        w.is_ptr_spec() ==> self.core.has(h) && self.settled_heap().decref_passes(h)
    }

    /// `audit_decref`が`w`で通った。物体は生きていて、共有の物体は`lin`ビットを持たず、
    /// 局所の物体は今のworkerのものである。
    pub closed spec fn decref_audited(&self, w: Word) -> bool {
        let h = w.bits_spec();
        w.is_ptr_spec() ==> self.core.has(h) && self.core.state(h) == BlockState::Live
            && self.release_ready(h)
    }

    /// `decref`の監査 (docs/spec/object-model.mdの「核の操作」)。構築中の物体を生きている物体にし、
    /// 検査モードでは`w`そのものに対する`decref`の確かめを全部行って`rc_decrements`を数える。
    /// 不死の物体では外に出ている参照の数も下げ、これが`decref`のその物体への仕事のすべてである。
    /// 速いモードでは生きている物体にするだけである。
    ///
    /// # Safety
    /// `decref`と同じ。
    pub unsafe fn audit_decref(&mut self, w: Word) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            old(self).word_in(w),
            !M::CHECKED ==> old(self).settleable(),
        ensures
            final(self).wf(),
            final(self).settled(),
            final(self).same_tokens(*old(self)),
            final(self).kept_live(*old(self)),
            M::CHECKED ==> final(self).words_kept(*old(self)),
            r is Err ==> *final(self) == old(self).settled_heap(),
            !M::CHECKED ==> r is Ok && *final(self) == old(self).settled_heap(),
            M::CHECKED ==> (r is Ok <==> old(self).audit_decref_passes(w)),
            M::CHECKED && r is Ok ==> final(self).decref_audited(w),
            old(self).decref_ok(w) ==> r is Ok || chain_err(r),
            old(self).decref_ok(w) && r is Ok ==> final(self).decref_halfway(*old(self), w),
    {
        let ghost c = self.decref_ok(w);
        proof {
            self.core.lemma_kept_live_settled();
        }
        self.settle();
        if !M::CHECKED || !w.is_ptr() {
            proof {
                if c {
                    self.core.lemma_evolved_self(w.bits_spec());
                }
            }
            return Ok(());
        }
        let h = self.header_of(w);
        let ghost mid = *self;
        proof {
            reveal(Core::building_wf);
            if c {
                self.core.lemma_readable(w);
                mid.core.lemma_frame_refl();
            }
        }
        let counted = self.release_audit(h, Ghost(None), Ghost(c))?;
        if counted {
            self.stats.rc_decrements = self.stats.rc_decrements.wrapping_add(1);
        }
        proof {
            self.core.lemma_kept_live_trans(mid.core, old(self).core);
            self.lemma_safe_frame(mid);
            if c && mid.core.rc_of(h@.addr) == 0 {
                self.lemma_after_step(mid, mid.core, h@.addr, w, -1);
                self.lemma_evolved_settled(*old(self), mid, w, -1);
            }
        }
        Ok(())
    }

    /// `audit_decref`の後の`decref`の本体。rcを動かす段と、最後の参照だったときの物体の解放、
    /// 子へのふつうの検査つきの`decref`を行い、`w`そのものには確かめも数え上げもしない。
    /// 検査モードの不死の物体は、監査が済ませたので触れない。速いモードでは`decref`そのものである。
    ///
    /// # Safety
    /// `decref`と同じ。検査モードでは、呼ぶ側が直前に`w`で`audit_decref`を呼んで`Ok`を得ていて、
    /// その後にヒープの操作を挟んでいない。
    pub unsafe fn decref_body(&mut self, w: Word) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            old(self).word_in(w),
            M::CHECKED ==> old(self).settled() && old(self).decref_audited(w),
            !M::CHECKED ==> old(self).decref_ok(w),
        ensures
            final(self).wf(),
            final(self).settled(),
            final(self).same_tokens(*old(self)),
            final(self).kept_live(*old(self)),
            M::CHECKED ==> final(self).words_kept(*old(self)),
            !M::CHECKED ==> r is Ok,
            M::CHECKED && !(w.is_ptr_spec() && old(self).rc_value(w) != 0) ==> r is Ok,
            M::CHECKED && !(w.is_ptr_spec() && old(self).rc_value(w) != 0) ==> *final(self) == *old(
                self,
            ),
            forall|pre: Heap<M>| #[trigger]
                old(self).decref_halfway(pre, w) ==> (r is Ok || chain_err(r)) && (r is Ok
                    ==> final(self).consistent() && final(self).evolved(pre, w, -1)),
    {
        let ghost c = self.decref_ok(w);
        if !M::CHECKED {
            return unsafe { self.decref(w) };
        }
        proof {
            self.core.lemma_kept_live_refl();
        }
        if !w.is_ptr() {
            proof {
                self.core.lemma_evolved_self(w.bits_spec());
            }
            return Ok(());
        }
        let h = self.header_of(w);
        let ghost s0 = self.core;
        proof {
            if c {
                self.core.lemma_readable(w);
                s0.lemma_frame_refl();
            }
        }
        let last = self.release_step(h, Ghost(None), Ghost(c));
        if last {
            let ghost s1 = self.core;
            let r = self.free_chain(h, Ghost(c));
            proof {
                self.core.lemma_kept_live_trans(s1, s0);
                self.core.lemma_same_words(s1);
                if c && r is Ok {
                    self.lemma_after_chain(*old(self), s0, s1, h@.addr, w);
                }
                self.lemma_safe_frame(*old(self));
            }
            r
        } else {
            proof {
                if c && s0.rc_of(h@.addr) != 0 {
                    self.lemma_after_step(*old(self), s0, h@.addr, w, -1);
                }
                self.lemma_safe_frame(*old(self));
            }
            Ok(())
        }
    }

    /// `checked_decref`の確かめは、不死の物体の外に出ている参照の数を除いて成り立つ。
    /// その数は監査がすでに下げている。
    closed spec fn release_ready(&self, h: usize) -> bool {
        let p = self.core.perm(h);
        let rc = self.core.rc_of(h);
        &&& self.core.state(h) == BlockState::Live || self.core.state(h) == BlockState::Building
        &&& p.prefix is Some
        &&& rc < 0 ==> !self.core.lin(h)
        &&& rc > 0 ==> p_owner(p) == self.worker
    }

    /// 参照を1つ手放し終えた後の約束 (`Ok(last)`のときの`release_ref`の事後条件)。
    closed spec fn release_done(
        &self,
        old: Heap<M>,
        h: *mut Header,
        edge: Option<Pos>,
        c: bool,
        last: bool,
    ) -> bool {
        &&& self.building == old.building
        &&& self.core.pages == old.core.pages
        &&& self.core.model@.tokens == old.core.model@.tokens
        &&& self.tokens == old.tokens
        &&& (c ==> self.core.full())
        &&& (M::CHECKED ==> self.core.safe_wf())
        &&& self.core.env == old.core.env
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
        &&& (c ==> self.core.released(old.core, h@.addr, edge, last))
        &&& self.core.dom() == old.core.dom()
        &&& (forall|b: usize| b != h@.addr ==> #[trigger] self.core.perms@[b] == old.core.perms@[b])
        &&& (forall|b: usize| b != h@.addr ==> #[trigger] self.core.state(b) == old.core.state(b))
        &&& (forall|w: Word| #[trigger] self.core.word_ok(w) == old.core.word_ok(w))
        &&& self.core.model@.building == old.core.model@.building
        &&& self.core.active() == old.core.active()
        &&& old.core.state(h@.addr) == BlockState::Live
        &&& self.core.state(h@.addr) == if last {
            BlockState::Dying
        } else {
            BlockState::Live
        }
        &&& self.core.perm(h@.addr).meta == old.core.perm(h@.addr).meta
        &&& self.core.perm(h@.addr).slots == old.core.perm(h@.addr).slots
        &&& self.core.perm(h@.addr).text == old.core.perm(h@.addr).text
        &&& self.core.kept_live(old.core)
        &&& (M::CHECKED && old.decref_twice_passes(h@.addr) ==> !last && self.decref_passes(
            h@.addr,
        ))
    }

    /// 参照を1つ手放し、最後の参照なら真を返す。箱はまだ空けない。`edge`は、解放の連鎖が手放す親の辺である。`c`は、
    /// モデルが合っていてモデルの前提を守った道である。
    fn release_ref(
        &mut self,
        h: *mut Header,
        Ghost(edge): Ghost<Option<Pos>>,
        Ghost(c): Ghost<bool>,
    ) -> (r: Result<bool, HeapError>)
        requires
            !M::CHECKED ==> c,
            c ==> old(self).core.full(),
            M::CHECKED ==> old(self).core.safe_wf(),
            old(self).core.checked() == M::CHECKED,
            old(self).core.has(h@.addr),
            h == old(self).core.block(h@.addr),
            old(self).core.model@.building is None,
            c ==> old(self).core.state(h@.addr) == BlockState::Live,
            old(self).region_tied(),
            c ==> (edge matches Some(e) ==> old(self).core.model@.edges.dom().contains(e) && old(
                self,
            ).core.model@.edges[e] == h@.addr && old(self).core.state(e.0) == BlockState::Dying),
            c ==> (edge is None && old(self).core.rc_of(h@.addr) != 0 ==> old(self).core.ext(
                h@.addr,
            ) >= 1),
        ensures
            final(self).building == old(self).building,
            c ==> r is Ok || chain_err(r),
            final(self).core.pages == old(self).core.pages,
            final(self).core.model@.tokens == old(self).core.model@.tokens,
            final(self).tokens == old(self).tokens,
            c ==> final(self).core.full(),
            M::CHECKED ==> final(self).core.safe_wf(),
            final(self).core.env == old(self).core.env,
            final(self).dummy == old(self).dummy,
            final(self).region == old(self).region,
            final(self).worker == old(self).worker,
            !M::CHECKED ==> r is Ok,
            r is Err ==> final(self).core == old(self).core,
            r matches Ok(last) ==> (c ==> final(self).core.released(
                old(self).core,
                h@.addr,
                edge,
                last,
            )),
            final(self).core.dom() == old(self).core.dom(),
            forall|b: usize|
                b != h@.addr ==> #[trigger] final(self).core.perms@[b] == old(self).core.perms@[b],
            forall|b: usize|
                b != h@.addr ==> #[trigger] final(self).core.state(b) == old(self).core.state(b),
            forall|w: Word| #[trigger] final(self).core.word_ok(w) == old(self).core.word_ok(w),
            final(self).core.model@.building == old(self).core.model@.building,
            final(self).core.active() == old(self).core.active(),
            r matches Ok(last) ==> old(self).core.state(h@.addr) == BlockState::Live
                && final(self).core.state(h@.addr) == if last {
                BlockState::Dying
            } else {
                BlockState::Live
            },
            final(self).core.perm(h@.addr).meta == old(self).core.perm(h@.addr).meta,
            final(self).core.perm(h@.addr).slots == old(self).core.perm(h@.addr).slots,
            final(self).core.perm(h@.addr).text == old(self).core.perm(h@.addr).text,
            final(self).core.kept_live(old(self).core),
            M::CHECKED && old(self).decref_passes(h@.addr) ==> r is Ok,
            M::CHECKED && old(self).decref_twice_passes(h@.addr) && r is Ok ==> r == Ok::<
                bool,
                HeapError,
            >(false) && final(self).decref_passes(h@.addr),
    {
        let ghost stepped = c && !(M::CHECKED && self.core.rc_of(h@.addr) == 0);
        let counted = self.release_audit(h, Ghost(edge), Ghost(c))?;
        let last = self.release_step(h, Ghost(edge), Ghost(stepped));
        if counted {
            self.stats.rc_decrements = self.stats.rc_decrements.wrapping_add(1);
        }
        Ok(last)
    }

    /// 参照を1つ手放す監査。検査モードの確かめと、不死の物体 (rcが0) ではその段の全部を行う。
    #[inline(always)]
    fn release_audit(
        &mut self,
        h: *mut Header,
        Ghost(edge): Ghost<Option<Pos>>,
        Ghost(c): Ghost<bool>,
    ) -> (r: Result<bool, HeapError>)
        requires
            !M::CHECKED ==> c,
            c ==> old(self).core.full(),
            M::CHECKED ==> old(self).core.safe_wf(),
            old(self).core.checked() == M::CHECKED,
            old(self).core.has(h@.addr),
            h == old(self).core.block(h@.addr),
            old(self).core.model@.building is None,
            c ==> old(self).core.state(h@.addr) == BlockState::Live,
            old(self).region_tied(),
            c ==> (edge matches Some(e) ==> old(self).core.model@.edges.dom().contains(e) && old(
                self,
            ).core.model@.edges[e] == h@.addr && old(self).core.state(e.0) == BlockState::Dying),
            c ==> (edge is None && old(self).core.rc_of(h@.addr) != 0 ==> old(self).core.ext(
                h@.addr,
            ) >= 1),
        ensures
            c ==> r is Ok || chain_err(r),
            !M::CHECKED ==> r == Ok::<bool, HeapError>(false),
            r is Err ==> *final(self) == *old(self),
            M::CHECKED ==> (r is Ok <==> old(self).decref_passes(h@.addr)),
            M::CHECKED && r is Ok ==> final(self).release_ready(h@.addr),
            final(self).core.rc_of(h@.addr) == old(self).core.rc_of(h@.addr),
            !(M::CHECKED && old(self).core.rc_of(h@.addr) == 0) ==> *final(self) == *old(self),
            final(self).stats == old(self).stats,
            M::CHECKED && old(self).core.rc_of(h@.addr) == 0 && r is Ok
                ==> final(self).release_done(*old(self), h, edge, c, false),
    {
        let counted = self.checked_decref(h)?;
        if !M::CHECKED {
            return Ok(false);
        }
        let n = self.core.rc_get(h);
        if n != 0 {
            return Ok(counted);
        }
        let ghost s0 = self.core;
        proof {
            s0.lemma_shape(h@.addr);
            if c {
                if s0.dom().contains(h@.addr) {
                    s0.lemma_at(h@.addr);
                }
            }
            reveal(Core::building_wf);
            assert(s0.state(h@.addr) == BlockState::Live);
            s0.lemma_code_state(h@.addr);
            if !s0.dom().contains(h@.addr) {
                s0.lemma_region_at(h@.addr);
            }
            if c {
                let rc = s0.rc_of(h@.addr);
                let o = Obj { rc, count: s0.model@.refs[h@.addr], stuck: s0.model@.stuck[h@.addr] };
                assert(false == (rc != 0 && decref_next(o).freed));
            }
        }
        self.core.count_ghost(
            Ghost(s0),
            Ghost(h@.addr),
            Ghost(false),
            Ghost(edge),
            Ghost(c),
            Ghost(false),
        );
        let ghost s1 = self.core;
        if counted {
            self.count_immortal(h, false);
            proof {
                if c {
                    self.core.lemma_recounted_released(s1, s0, h@.addr, edge);
                }
            }
        }
        proof {
            assert(self.core.model == s1.model);
            assert forall|b: usize| b != h@.addr implies #[trigger] self.core.state(b) == s0.state(
                b,
            ) by {
                assert(s1.state(b) == s0.state(b));
            }
            assert(self.core.active() =~= s0.active());
            self.core.lemma_kept_live_at(s0, h@.addr);
        }
        Ok(counted)
    }

    /// 参照を1つ手放す本体。rcを動かす段である。検査モードの不死の物体は、監査が済ませている。
    #[inline(always)]
    fn release_step(
        &mut self,
        h: *mut Header,
        Ghost(edge): Ghost<Option<Pos>>,
        Ghost(c): Ghost<bool>,
    ) -> (last: bool)
        requires
            !M::CHECKED ==> c,
            c ==> old(self).core.full(),
            M::CHECKED ==> old(self).core.safe_wf(),
            old(self).core.checked() == M::CHECKED,
            old(self).core.has(h@.addr),
            h == old(self).core.block(h@.addr),
            old(self).core.model@.building is None,
            c ==> old(self).core.state(h@.addr) == BlockState::Live,
            old(self).region_tied(),
            c ==> (edge matches Some(e) ==> old(self).core.model@.edges.dom().contains(e) && old(
                self,
            ).core.model@.edges[e] == h@.addr && old(self).core.state(e.0) == BlockState::Dying),
            c ==> (edge is None && old(self).core.rc_of(h@.addr) != 0 ==> old(self).core.ext(
                h@.addr,
            ) >= 1),
            M::CHECKED ==> old(self).release_ready(h@.addr),
        ensures
            final(self).stats == old(self).stats,
            M::CHECKED && old(self).core.rc_of(h@.addr) == 0 ==> *final(self) == *old(self)
                && !last,
            !(M::CHECKED && old(self).core.rc_of(h@.addr) == 0) ==> final(self).release_done(
                *old(self),
                h,
                edge,
                c,
                last,
            ),
    {
        let n = self.core.rc_get(h);
        if M::CHECKED && n == 0 {
            return false;
        }
        let ghost s0 = self.core;
        proof {
            s0.lemma_shape(h@.addr);
            if c {
                if s0.dom().contains(h@.addr) {
                    s0.lemma_at(h@.addr);
                }
            }
            if M::CHECKED {
                reveal(Core::building_wf);
                assert(s0.state(h@.addr) == BlockState::Live);
                s0.lemma_code_state(h@.addr);
            }
            if !s0.dom().contains(h@.addr) {
                // 塊の物体は rc 0 なので、書き込む道に進むのはこのヒープの物体だけである
                s0.lemma_region_at(h@.addr);
            }
        }
        let state = if M::CHECKED {
            self.core.prefix_state_get(h)
        } else {
            0
        };
        let last = match rc::decref_step(n) {
            DecrefStep::Store(m) => {
                self.core.rc_put(h, m);
                false
            },
            DecrefStep::Free => true,
            DecrefStep::Shared => self.core.rc_down_shared(h),
            DecrefStep::Skip => false,
        };
        proof {
            if c {
                let rc = s0.rc_of(h@.addr);
                let o = Obj { rc, count: s0.model@.refs[h@.addr], stuck: s0.model@.stuck[h@.addr] };
                assert(last == (rc != 0 && decref_next(o).freed));
            }
        }
        // 最後の参照と決めた物体は、検査モードでは前置きも「空ける途中」にする。同じ物体にもう一度届いたときに、
        // 生きていない物体として断るためである (docs/spec/object-model.md の「検査モードの約束」)
        if M::CHECKED && last {
            proof {
                check::lemma_set_code(state, 0);
            }
            self.core.prefix_state_put(h, state & !3u32);
        }
        self.core.count_ghost(
            Ghost(s0),
            Ghost(h@.addr),
            Ghost(false),
            Ghost(edge),
            Ghost(c),
            Ghost(last),
        );
        let ghost s1 = self.core;
        proof {
            assert(self.core.model == s1.model);
            assert forall|b: usize| b != h@.addr implies #[trigger] self.core.state(b) == s0.state(
                b,
            ) by {
                assert(s1.state(b) == s0.state(b));
            }
            assert(self.core.active() =~= s0.active());
            self.core.lemma_kept_live_at(s0, h@.addr);
        }
        last
    }

    /// 最後の参照を失った `root` を空け、それで最後の参照を失った物体を続けて空ける。
    // `decref` の速い道から呼ぶので、展開させずに速い道を小さく保つ
    #[inline(never)]
    fn free_chain(&mut self, root: *mut Header, Ghost(c): Ghost<bool>) -> (r: Result<(), HeapError>)
        requires
            !M::CHECKED ==> c,
            old(self).region_tied(),
            c ==> old(self).core.full(),
            M::CHECKED ==> old(self).core.safe_wf(),
            old(self).core.checked() == M::CHECKED,
            old(self).core.dom().contains(root@.addr),
            root == old(self).core.block(root@.addr),
            old(self).core.state(root@.addr) == BlockState::Dying,
            c ==> old(self).core.edges_complete(root@.addr),
            c ==> forall|b: usize|
                #![trigger old(self).core.state(b)]
                old(self).core.dom().contains(b) && b != root@.addr ==> old(self).core.state(b)
                    != BlockState::Dying,
            old(self).core.model@.building is None,
        ensures
            final(self).building == old(self).building,
            M::CHECKED ==> final(self).core.dom() == old(self).core.dom(),
            M::CHECKED ==> final(self).core.pages == old(self).core.pages,
            final(self).core.model@.tokens == old(self).core.model@.tokens,
            final(self).tokens == old(self).tokens,
            !M::CHECKED ==> r is Ok,
            c ==> r is Ok || chain_err(r),
            c ==> final(self).core.full(),
            M::CHECKED ==> final(self).core.safe_wf(),
            final(self).core.env == old(self).core.env,
            c && r is Ok ==> final(self).core.quiet() && final(self).core.evolved(
                old(self).core,
                0,
                0,
            ),
            final(self).core.kept_live(old(self).core),
            final(self).core.model@.building is None,
            final(self).dummy == old(self).dummy,
            final(self).region == old(self).region,
            final(self).worker == old(self).worker,
    {
        proof {
            self.core.lemma_shape(root@.addr);
        }
        let (first, n) = self.core.scan_get(root);
        let ghost s0 = self.core;
        proof {
            if c {
                s0.lemma_evolved_self(0);
                s0.lemma_draining_root(root, first as int, n as int);
            }
        }
        // 走査する語のない物体は子を持たないので、作業リストに触れずに箱を空ける
        // (docs/spec/object-model.mdの「核の操作」)。種類ではなく走査する語の数で分けるのは、`String`、`Bytes`、
        // `Raw`、`Float`、`BigInt`、`Foreign`と走査する語のない`Data`が一度の比較でこの道に入り、種類を並べると比較が
        // 増えるからである
        if n == 0 {
            self.free_box(root, Ghost(c));
            proof {
                self.core.lemma_tokens_kept_step(s0, s0, root@.addr);
                if c {
                    self.core.lemma_drained_one(
                        s0,
                        s0,
                        root,
                        first as int,
                        Set::empty(),
                        Seq::empty(),
                    );
                    self.core.lemma_work_empty(Seq::empty());
                }
            }
            return Ok(());
        }
        let mut work = Vec::new();
        mem::swap(&mut work, &mut self.work);
        work.clear();
        proof {
            assert(work@ =~= Seq::<Word>::empty());
        }
        // 根は作業リストに積まずに渡す。積んですぐに取り出す手間を省くためである
        let r = self.drain_from(&mut work, root, first, n, Ghost(c));
        work.clear();
        mem::swap(&mut work, &mut self.work);
        r
    }

    /// 作業リストの最後の物体を取り出し、`drain_from`で作業リストが空になるまで空ける。
    #[inline]
    fn drain(&mut self, work: &mut Vec<Word>, Ghost(c): Ghost<bool>) -> (r: Result<(), HeapError>)
        requires
            !M::CHECKED ==> c,
            old(self).region_tied(),
            c ==> old(self).core.full(),
            c ==> old(self).core.work_ok(old(work)@),
            M::CHECKED ==> old(self).core.safe_wf(),
            M::CHECKED ==> old(self).core.safe_work(old(work)@, None),
            old(self).core.checked() == M::CHECKED,
            old(self).core.model@.building is None,
        ensures
            final(self).building == old(self).building,
            M::CHECKED ==> final(self).core.dom() == old(self).core.dom(),
            M::CHECKED ==> final(self).core.pages == old(self).core.pages,
            final(self).core.model@.tokens == old(self).core.model@.tokens,
            final(self).tokens == old(self).tokens,
            !M::CHECKED ==> r is Ok,
            c ==> r is Ok || chain_err(r),
            c ==> final(self).core.full(),
            M::CHECKED ==> final(self).core.safe_wf(),
            final(self).core.env == old(self).core.env,
            c && r is Ok ==> final(self).core.quiet() && final(self).core.evolved(
                old(self).core,
                0,
                0,
            ),
            final(self).core.tokens_kept(old(self).core),
            final(self).core.kept_live(old(self).core),
            final(self).core.model@.building is None,
            final(self).dummy == old(self).dummy,
            final(self).region == old(self).region,
            final(self).worker == old(self).worker,
    {
        let ghost s0 = self.core;
        let ghost before = work@;
        let w = match work.pop() {
            Some(w) => w,
            None => {
                proof {
                    s0.lemma_kept_live_refl();
                    if c {
                        s0.lemma_evolved_self(0);
                        s0.lemma_work_empty(work@);
                    }
                }
                return Ok(());
            },
        };
        proof {
            if c {
                s0.lemma_work_pop(before, work@, w);
            }
            if M::CHECKED {
                s0.lemma_safe_work_pop(before, work@, w);
            }
        }
        let h = self.header_of(w);
        proof {
            self.core.lemma_shape(h@.addr);
        }
        let (first, n) = self.core.scan_get(h);
        proof {
            if c {
                s0.lemma_evolved_self(0);
                self.core.lemma_draining_start(h, w, first as int, n as int, work@);
            }
        }
        self.drain_from(work, h, first, n, Ghost(c))
    }

    /// 子を手放している途中の`h`から始め、作業リストが空になるまで物体を空ける。最後の参照を失った子は作業リストに
    /// 積み、子は走査の逆の順に手放す。最初のフィールドを先に、最後のフィールド (consセルの残りのリスト) を後に空けて、
    /// 作業リストを短く保つためである。`h`は作業リストに積まずに受け取るので、根も取り出した物体も同じ道を通る。
    #[inline(never)]
    fn drain_from(
        &mut self,
        work: &mut Vec<Word>,
        h: *mut Header,
        first: usize,
        n: usize,
        Ghost(c): Ghost<bool>,
    ) -> (r: Result<(), HeapError>)
        requires
            !M::CHECKED ==> c,
            old(self).region_tied(),
            c ==> old(self).core.full(),
            c ==> old(self).core.draining(h, first as int, n as int, Set::empty(), old(work)@),
            M::CHECKED ==> old(self).core.safe_wf(),
            M::CHECKED ==> old(self).core.safe_work(old(work)@, Some(h@.addr)),
            old(self).core.checked() == M::CHECKED,
            old(self).core.model@.building is None,
            old(self).core.dom().contains(h@.addr),
            h == old(self).core.block(h@.addr),
            old(self).core.state(h@.addr) == BlockState::Dying,
            first == p_first(old(self).core.perm(h@.addr)),
            n == p_count(old(self).core.perm(h@.addr)),
            first + n <= old(self).core.cap(h@.addr),
        ensures
            final(self).building == old(self).building,
            M::CHECKED ==> final(self).core.dom() == old(self).core.dom(),
            M::CHECKED ==> final(self).core.pages == old(self).core.pages,
            final(self).core.model@.tokens == old(self).core.model@.tokens,
            final(self).tokens == old(self).tokens,
            !M::CHECKED ==> r is Ok,
            c ==> r is Ok || chain_err(r),
            c ==> final(self).core.full(),
            M::CHECKED ==> final(self).core.safe_wf(),
            final(self).core.env == old(self).core.env,
            c && r is Ok ==> final(self).core.quiet() && final(self).core.evolved(
                old(self).core,
                0,
                0,
            ),
            final(self).core.tokens_kept(old(self).core),
            final(self).core.kept_live(old(self).core),
            final(self).core.model@.building is None,
            final(self).dummy == old(self).dummy,
            final(self).region == old(self).region,
            final(self).worker == old(self).worker,
    {
        let ghost s0 = self.core;
        proof {
            s0.lemma_kept_live_refl();
            if c {
                s0.lemma_evolved_self(0);
            }
        }
        let mut h = h;
        let mut first = first;
        let mut n = n;
        // `while let`では取り出す前の作業リストをghostの値に取れないので、`loop`の終わりで`match`して取り出す
        loop
            invariant_except_break
                c ==> self.core.draining(h, first as int, n as int, Set::empty(), work@),
                M::CHECKED ==> self.core.safe_work(work@, Some(h@.addr)),
                self.core.dom().contains(h@.addr),
                h == self.core.block(h@.addr),
                self.core.state(h@.addr) == BlockState::Dying,
                first == p_first(self.core.perm(h@.addr)),
                n == p_count(self.core.perm(h@.addr)),
                first + n <= self.core.cap(h@.addr),
            invariant
                !M::CHECKED ==> c,
                self.region_tied(),
                M::CHECKED ==> self.core.dom() == old(self).core.dom(),
                M::CHECKED ==> self.core.pages == old(self).core.pages,
                self.building == old(self).building,
                self.tokens == old(self).tokens,
                self.core.model@.tokens == old(self).core.model@.tokens,
                c ==> self.core.full(),
                M::CHECKED ==> self.core.safe_wf(),
                self.core.checked() == M::CHECKED,
                self.core.env == old(self).core.env,
                c ==> self.core.evolved(s0, 0, 0),
                self.core.tokens_kept(s0),
                self.core.kept_live(s0),
                s0 == old(self).core,
                self.core.model@.building is None,
                self.dummy == old(self).dummy,
                self.region == old(self).region,
                self.worker == old(self).worker,
            ensures
                work@.len() == 0,
                c ==> self.core.work_ok(work@),
            decreases self.core.active().len(),
        {
            let ghost s1 = self.core;
            let mut i = n;
            while i > 0
                invariant
                    !M::CHECKED ==> c,
                    self.region_tied(),
                    M::CHECKED ==> self.core.dom() == old(self).core.dom(),
                    M::CHECKED ==> self.core.pages == old(self).core.pages,
                    self.building == old(self).building,
                    self.tokens == old(self).tokens,
                    self.core.model@.tokens == old(self).core.model@.tokens,
                    c ==> self.core.full(),
                    M::CHECKED ==> self.core.safe_wf(),
                    self.core.checked() == M::CHECKED,
                    self.core.env == old(self).core.env,
                    c ==> self.core.draining(h, first as int, i as int, Set::empty(), work@),
                    M::CHECKED ==> self.core.safe_work(work@, Some(h@.addr)),
                    self.core.dom().contains(h@.addr),
                    h == self.core.block(h@.addr),
                    self.core.state(h@.addr) == BlockState::Dying,
                    first == p_first(self.core.perm(h@.addr)),
                    n == p_count(self.core.perm(h@.addr)),
                    first + n <= self.core.cap(h@.addr),
                    i <= n,
                    c ==> self.core.evolved(s0, 0, 0),
                    self.core.tokens_kept(s0),
                    self.core.kept_live(s0),
                    s0 == old(self).core,
                    self.core.model@.building is None,
                    self.core.active() == s1.active(),
                    self.dummy == old(self).dummy,
                    self.region == old(self).region,
                    self.worker == old(self).worker,
                decreases i,
            {
                i -= 1;
                proof {
                    if c {
                        self.core.lemma_draining_slot(
                            h,
                            first as int,
                            i as int,
                            Set::empty(),
                            work@,
                        );
                    }
                    if M::CHECKED {
                        self.core.lemma_safe_at(h@.addr);
                        assert(p_scanned(self.core.perm(h@.addr), (first + i) as int));
                    }
                }
                let child = self.core.slot_get(h, first + i);
                if child.is_ptr() {
                    let c_h = self.header_of(child);
                    let ghost s3 = self.core;
                    let ghost wb = work@;
                    let last = self.release_ref(
                        c_h,
                        Ghost(Some((h@.addr, (first + i) as int))),
                        Ghost(c),
                    )?;
                    if last {
                        work.push(child);
                    }
                    proof {
                        self.core.lemma_tokens_kept_step(s3, s0, c_h@.addr);
                        self.core.lemma_kept_live_trans(s3, s0);
                        if c {
                            self.core.lemma_draining_step(
                                s3,
                                s0,
                                h,
                                first as int,
                                i as int,
                                Set::empty(),
                                child,
                                last,
                                wb,
                                work@,
                            );
                        }
                        if M::CHECKED {
                            self.core.lemma_safe_work_step(s3, wb, work@, h@.addr, child, last);
                        }
                    }
                } else {
                    proof {
                        if c {
                            self.core.lemma_draining_skip(
                                h,
                                first as int,
                                i as int,
                                Set::empty(),
                                work@,
                            );
                        }
                    }
                }
            }
            let ghost pre = self.core;
            self.free_box(h, Ghost(c));
            proof {
                self.core.lemma_tokens_kept_step(pre, s0, h@.addr);
                self.core.lemma_kept_live_trans(pre, s0);
                if c {
                    self.core.lemma_drained_one(pre, s0, h, first as int, Set::empty(), work@);
                }
                if M::CHECKED {
                    self.core.lemma_safe_work_freed(pre, work@, h@.addr);
                }
                assert(pre.active().contains(h@.addr));
                vstd::set::lemma_set_remove_len(pre.active(), h@.addr);
            }
            let ghost before = work@;
            let w = match work.pop() {
                Some(w) => w,
                None => break,
            };
            proof {
                if c {
                    self.core.lemma_work_pop(before, work@, w);
                }
                if M::CHECKED {
                    self.core.lemma_safe_work_pop(before, work@, w);
                }
            }
            h = self.header_of(w);
            proof {
                self.core.lemma_shape(h@.addr);
            }
            let (f, m) = self.core.scan_get(h);
            proof {
                if c {
                    self.core.lemma_draining_start(h, w, f as int, m as int, work@);
                }
            }
            first = f;
            n = m;
        }
        proof {
            if c {
                self.core.lemma_work_empty(work@);
            }
        }
        Ok(())
    }

    /// 箱を空ける。ほかのヒープのページの物体はそのヒープに返す。速いモードで破棄処理のない局所の物体は、空きリストに
    /// 積むだけで済ませる。破棄処理を呼ぶ物体と検査モードは `free_box_slow` に任せる。
    // 展開すると `release` と `release_reuse` が大きくなり、呼ぶ側に展開されなくなる。そうなると、呼ぶ側が渡す `keep`
    // の定数で枝を畳めない。速いモードの局所の道は関数を呼ばない葉の道に保ち、退避するレジスタを持たせない
    // (docs/implementation/benchmarks.md の「局所の解放の費用とコード生成単位」)
    #[inline(never)]
    fn free_box(&mut self, h: *mut Header, Ghost(c): Ghost<bool>)
        requires
            !M::CHECKED ==> c,
            c ==> old(self).core.full(),
            c ==> forall|j: int|
                !(#[trigger] old(self).core.model@.edges.dom().contains((h@.addr, j))),
            M::CHECKED ==> old(self).core.safe_wf(),
            old(self).core.checked() == M::CHECKED,
            old(self).core.dom().contains(h@.addr),
            h == old(self).core.block(h@.addr),
            old(self).core.state(h@.addr) == BlockState::Dying,
        ensures
            final(self).building == old(self).building,
            M::CHECKED ==> final(self).core.pages == old(self).core.pages,
            final(self).core.model@.tokens == old(self).core.model@.tokens,
            final(self).tokens == old(self).tokens,
            c ==> final(self).core.full(),
            M::CHECKED ==> final(self).core.safe_wf(),
            c ==> final(self).core.boxed_off(old(self).core, h@.addr),
            final(self).core.env == old(self).core.env,
            final(self).core.active() == old(self).core.active().remove(h@.addr),
            forall|b: usize|
                b != h@.addr && old(self).core.dom().contains(b)
                    ==> final(self).core.dom().contains(b) && #[trigger] final(self).core.perms@[b]
                    == old(self).core.perms@[b],
            forall|b: usize|
                b != h@.addr ==> #[trigger] final(self).core.state(b) == old(self).core.state(b),
            forall|w: Word|
                old(self).core.word_ok(w) && (w.is_ptr_spec() ==> w.bits_spec() != h@.addr)
                    ==> #[trigger] final(self).core.word_ok(w),
            M::CHECKED ==> final(self).core.dom() == old(self).core.dom(),
            M::CHECKED ==> forall|w: Word| #[trigger]
                final(self).core.word_ok(w) == old(self).core.word_ok(w),
            final(self).core.model@.building == old(self).core.model@.building,
            old(self).core.model@.building is None ==> final(self).core.kept_live(old(self).core),
            final(self).dummy == old(self).dummy,
            final(self).region == old(self).region,
            final(self).worker == old(self).worker,
    {
        let ghost s0 = self.core;
        proof {
            s0.lemma_shape(h@.addr);
            if c {
                s0.lemma_at(h@.addr);
                reveal(Core::refs_wf);
                assert(s0.counted_wf(h@.addr));
            }
        }
        if M::CHECKED {
            // 局所の物体の最後の `decref` は rc を 1 のまま残す。共有の物体は数から外してあるので、rc が 0 か負で届く
            if self.core.rc_get(h) > 0 {
                let owner = self.core.prefix_first_get(h);
                self.owned.count_id(owner, false);
            }
        }
        let tracked hdr = self.core.pages.tracked_block_header(h@.addr);
        proof {
            self.core.pages.lemma_carved_page(h@.addr);
        }
        if !self.core.pages.owns(h, Tracked(hdr)) {
            // ほかのヒープのページの物体は、そのヒープに返す (docs/spec/object-model.md の「別のスレッドからの解放」)。
            // モデルの `dom` はこのヒープのページのブロックだけを持つので、証明の上ではこの道に来ない。来るのは、
            // ほかのヒープの語を受けた呼び出しで、その語の前提は信頼の一覧の T14 の約束による
            self.free_remote(h);
            return;
        }
        if M::CHECKED || self.core.meta_get(h).has_finalizer() {
            self.free_box_slow(h, Ghost(c));
            return;
        }
        let tracked mut perm = self.core.perms.borrow_mut().tracked_remove(h@.addr);
        proof {
            self.core.model = Ghost(
                Model {
                    state: s0.model@.state.remove(h@.addr),
                    refs: s0.model@.refs.remove(h@.addr),
                    stuck: s0.model@.stuck.remove(h@.addr),
                    owner: s0.model@.owner.remove(h@.addr),
                    written: s0.model@.written.remove(h@.addr),
                    ..s0.model@
                },
            );
        }
        self.core.pages.free(h, Tracked(perm));
        proof {
            self.core.lemma_block_released(s0, h@.addr);
            assert(self.core.active() =~= s0.active().remove(h@.addr));
            assert(self.core.dom() =~= s0.dom().remove(h@.addr));
            if s0.model@.building is None {
                self.core.lemma_kept_live_at(s0, h@.addr);
            }
        }
    }

    /// `free_box` の残りの道。`Foreign` なら破棄処理を呼ぶ。破棄処理が panic しても同じ値を二度破棄しないように、箱を
    /// 先に死んだことにしてから呼ぶ (箱は漏れてよい)。検査モードは箱を使い回さず、前置きを「解放」にして隔離する。
    /// 検査モードの持ち主の数は `free_box` が直してある。
    #[cold]
    #[inline(never)]
    fn free_box_slow(&mut self, h: *mut Header, Ghost(c): Ghost<bool>)
        requires
            !M::CHECKED ==> c,
            c ==> old(self).core.full(),
            c ==> forall|j: int|
                !(#[trigger] old(self).core.model@.edges.dom().contains((h@.addr, j))),
            M::CHECKED ==> old(self).core.safe_wf(),
            old(self).core.checked() == M::CHECKED,
            old(self).core.dom().contains(h@.addr),
            h == old(self).core.block(h@.addr),
            old(self).core.state(h@.addr) == BlockState::Dying,
        ensures
            final(self).building == old(self).building,
            M::CHECKED ==> final(self).core.pages == old(self).core.pages,
            final(self).core.model@.tokens == old(self).core.model@.tokens,
            final(self).tokens == old(self).tokens,
            c ==> final(self).core.full(),
            M::CHECKED ==> final(self).core.safe_wf(),
            c ==> final(self).core.boxed_off(old(self).core, h@.addr),
            final(self).core.env == old(self).core.env,
            final(self).core.active() == old(self).core.active().remove(h@.addr),
            forall|b: usize|
                b != h@.addr && old(self).core.dom().contains(b)
                    ==> final(self).core.dom().contains(b) && #[trigger] final(self).core.perms@[b]
                    == old(self).core.perms@[b],
            forall|b: usize|
                b != h@.addr ==> #[trigger] final(self).core.state(b) == old(self).core.state(b),
            forall|w: Word|
                old(self).core.word_ok(w) && (w.is_ptr_spec() ==> w.bits_spec() != h@.addr)
                    ==> #[trigger] final(self).core.word_ok(w),
            M::CHECKED ==> final(self).core.dom() == old(self).core.dom(),
            M::CHECKED ==> forall|w: Word| #[trigger]
                final(self).core.word_ok(w) == old(self).core.word_ok(w),
            final(self).core.model@.building == old(self).core.model@.building,
            old(self).core.model@.building is None ==> final(self).core.kept_live(old(self).core),
            final(self).dummy == old(self).dummy,
            final(self).region == old(self).region,
            final(self).worker == old(self).worker,
    {
        let ghost s0 = self.core;
        let meta = self.core.meta_get(h);
        let finalizer = if meta.has_finalizer() {
            let tracked p = self.core.perms.borrow().tracked_borrow(h@.addr);
            proof {
                s0.lemma_shape(h@.addr);
            }
            Some(finalizer_of(h, Tracked(p)))
        } else {
            None
        };
        proof {
            s0.lemma_shape(h@.addr);
            if c {
                s0.lemma_at(h@.addr);
                reveal(Core::refs_wf);
                assert(s0.counted_wf(h@.addr));
            }
        }
        let tracked mut perm = self.core.perms.borrow_mut().tracked_remove(h@.addr);
        if M::CHECKED {
            let tracked mut pre = perm.prefix.tracked_unwrap();
            mark_freed(h, Tracked(&mut pre));
            proof {
                perm.prefix = Some(pre);
            }
            self.quarantined = self.quarantined.wrapping_add(self.core.pages.block_bytes(h));
            self.stats.live = self.stats.live.wrapping_sub(1);
        } else if finalizer.is_some() {
            ptr_mut_write(meta_ptr(h), Tracked(&mut perm.meta), FREE_META);
        }
        if let Some(f) = finalizer {
            run_finalizer(f, Tracked(&perm));
        }
        if !M::CHECKED {
            proof {
                self.core.model = Ghost(
                    Model {
                        state: s0.model@.state.remove(h@.addr),
                        refs: s0.model@.refs.remove(h@.addr),
                        stuck: s0.model@.stuck.remove(h@.addr),
                        owner: s0.model@.owner.remove(h@.addr),
                        written: s0.model@.written.remove(h@.addr),
                        ..s0.model@
                    },
                );
            }
            self.core.pages.free(h, Tracked(perm));
            proof {
                self.core.lemma_block_released(s0, h@.addr);
                assert(self.core.active() =~= s0.active().remove(h@.addr));
                assert(self.core.dom() =~= s0.dom().remove(h@.addr));
                if s0.model@.building is None {
                    self.core.lemma_kept_live_at(s0, h@.addr);
                }
            }
        } else {
            proof {
                self.core.perms.borrow_mut().tracked_insert(h@.addr, perm);
                self.core.model = Ghost(
                    Model {
                        state: s0.model@.state.insert(h@.addr, BlockState::Freed),
                        ..s0.model@
                    },
                );
                assert(self.core.perms@.dom() =~= s0.perms@.dom());
                if c {
                    self.core.lemma_block_freed(s0, h@.addr);
                }
                self.core.lemma_safe_freed(s0, h@.addr);
                assert(self.core.active() =~= s0.active().remove(h@.addr));
                assert forall|w: Word| #[trigger] self.core.word_ok(w) == s0.word_ok(w) by {}
                if s0.model@.building is None {
                    self.core.lemma_kept_live_at(s0, h@.addr);
                }
            }
        }
    }

    /// ほかのヒープのページの物体の箱を空け、そのヒープに返す。`Foreign` なら先に破棄処理を呼ぶ。速いモードでは、
    /// 破棄処理が panic しても二度呼ばれないように、先に `meta` を種類 `Free` にする。検査モードでは前置きを「解放」に
    /// する。このヒープの数、隔離のバイト数、確保器には触れない。
    // 局所の解放の道を小さく保つため、展開させない
    #[inline(never)]
    fn free_remote(&mut self, h: *mut Header)
        requires
            old(self).core.sound(),
            old(self).core.dom().contains(h@.addr),
            h == old(self).core.block(h@.addr),
            old(self).core.checked() == M::CHECKED,
    {
        proof {
            self.core.lemma_shape(h@.addr);
        }
        let meta = self.core.meta_get(h);
        let finalizer = if meta.has_finalizer() {
            let tracked p = self.core.perms.borrow().tracked_borrow(h@.addr);
            Some(finalizer_of(h, Tracked(p)))
        } else {
            None
        };
        let sink = page_sink_of(h, Tracked(None));
        let tracked mut perm = self.core.perms.borrow_mut().tracked_remove(h@.addr);
        if M::CHECKED {
            // 前置きを書く前から、積んでいる途中であることを持ち主の検査に見せる
            sink_enter(sink);
            let tracked mut pre = perm.prefix.tracked_unwrap();
            mark_freed(h, Tracked(&mut pre));
            proof {
                perm.prefix = Some(pre);
            }
            self.stats.remote_frees = self.stats.remote_frees.wrapping_add(1);
        } else if finalizer.is_some() {
            ptr_mut_write(meta_ptr(h), Tracked(&mut perm.meta), FREE_META);
        }
        if let Some(f) = finalizer {
            run_finalizer(f, Tracked(&perm));
        }
        remote_push(h, sink, Tracked(perm), M::CHECKED, self.core.pages.control());
    }
}

impl<M: Mode> Heap<M> {
    pub closed spec fn meta_of(&self, w: Word) -> u32 {
        self.core.meta_bits(w.bits_spec())
    }

    /// `w` の i 語目は走査する語である。
    pub closed spec fn scanned_at(&self, w: Word, i: int) -> bool {
        self.core.scanned(w.bits_spec(), i)
    }

    /// `w` の i 語目は生の語である。種類はペイロードが不透明な種類 (`Foreign`、`String`、`Bytes`、`Raw`) でなく、i 語目は走査する語の後でブロックの中にある。
    pub closed spec fn raw_at(&self, w: Word, i: int) -> bool {
        let h = w.bits_spec();
        &&& !self.core.kind(h).opaque_spec()
        &&& p_first(self.core.perm(h)) + p_count(self.core.perm(h)) <= i < self.core.cap(h)
    }

    /// `w` の物理的な i 語目は書いてある。
    pub closed spec fn written_at(&self, w: Word, i: int) -> bool {
        p_init(self.core.perm(w.bits_spec()), i)
    }

    /// `w` の物理的な i 語目の値。
    pub closed spec fn word_at(&self, w: Word, i: int) -> Word {
        p_word(self.core.perm(w.bits_spec()), i)
    }

    /// `w` の走査する語の i 番目の値。
    pub closed spec fn scanned_word(&self, w: Word, i: int) -> Word {
        let p = self.core.perm(w.bits_spec());
        p_word(p, p_first(p) + i)
    }

    /// `tobj` の `Int` の値。即値ならその値、物体なら `BigInt` の中身である。
    pub closed spec fn int_value(&self, w: Word) -> i64 {
        if w.is_imm_spec() {
            crate::word::imm_value_spec(w.bits_spec())
        } else {
            p_word(self.core.perm(w.bits_spec()), BOX_VALUE_WORD as int).bits_spec() as i64
        }
    }

    /// `tobj` の `Float` のビット列。物体の値の語である。
    pub closed spec fn float_bits(&self, w: Word) -> u64 {
        p_word(self.core.perm(w.bits_spec()), BOX_VALUE_WORD as int).bits_spec() as u64
    }

    /// `w` の物体は、ほかのスレッドが読めない。構築中か、rc が正の生きている物体である。
    pub closed spec fn writable(&self, w: Word) -> bool {
        let h = w.bits_spec();
        &&& self.core.word_ok(w)
        &&& self.core.state(h) == BlockState::Building || (self.core.state(h) == BlockState::Live
            && self.core.rc_of(h) > 0)
    }

    /// 検査モードの `dup` の確かめが通る。生きていて `lin` ビットがなく、rc が正なら持ち主が今の worker である。
    /// 基本操作は、状態を変える前にこれを確かめて、後の `dup` が `Err` を返さないようにする。
    pub closed spec fn dup_passes(&self, w: Word) -> bool {
        let h = w.bits_spec();
        w.is_ptr_spec() ==> {
            &&& self.core.has(h)
            &&& self.core.settled_state(h) == BlockState::Live
            &&& !self.core.lin(h)
            &&& self.core.rc_of(h) > 0 ==> p_owner(self.core.perm(h)) == self.worker
        }
    }

    /// 検査モードの `set_field` の確かめが通る。生きている局所の物体で、持ち主が今の worker で、i 語目は走査する語
    /// である。確保したばかりの物体はこれを満たす。
    pub closed spec fn set_passes(&self, w: Word, i: int) -> bool {
        let h = w.bits_spec();
        &&& w.is_ptr_spec()
        &&& self.core.has(h)
        &&& self.core.state(h) == BlockState::Live
        &&& self.core.scanned(h, i)
        &&& self.core.rc_of(h) > 0
        &&& p_owner(self.core.perm(h)) == self.worker
    }

    /// 検査モードの`set_field`の確かめは、`alloc_immortal`で作った構築中の物体のi語目が走査する語なら通る。
    pub closed spec fn immortal_set_passes(&self, w: Word, i: int) -> bool {
        let h = w.bits_spec();
        &&& w.is_ptr_spec()
        &&& self.core.model@.building == Some(h)
        &&& self.core.rc_of(h) == 0
        &&& self.core.scanned(h, i)
    }

    /// 検査モードの`set_field`と`set_raw`が、書く物体に行う確かめが通る。物体は読めて、ほかのスレッドが読めず
    /// (`unshared`)、局所の物体は持ち主が今のworkerである。
    pub closed spec fn store_passes(&self, w: Word) -> bool {
        let h = w.bits_spec();
        &&& self.readable(w)
        &&& self.unshared(w)
        &&& self.core.rc_of(h) > 0 ==> p_owner(self.core.perm(h)) == self.worker
    }

    pub closed spec fn tag_of(&self, w: Word) -> u16 {
        bits_tag(self.core.meta_bits(w.bits_spec()))
    }

    /// `w` の物体の `meta` の `scan`。255 なら、走査する語の数はペイロードの先頭の語にある。
    pub closed spec fn scan_of(&self, w: Word) -> u8 {
        bits_scan(self.core.meta_bits(w.bits_spec()))
    }

    /// 呼ぶ前と後の両方で生きているブロックは、`meta`、走査する語、生の語、文字列のバイト、rc の符号、持ち主を変えない。
    /// 後で生きているブロックは、前も生きていた。外の参照を持たない物体 (リストの後ろの節点など) についても言うので、
    /// `decref` の後に、残った物体を辺でたどった先の中身と、`owned` と `lin` ビットの条件を言える。モードによらず、
    /// モデルの前提が崩れていても成り立つ。
    pub closed spec fn kept_live(&self, old: Heap<M>) -> bool {
        self.core.kept_live(old.core)
    }

    /// `old` で `word_in` だった語は、どれも `word_in` のままである。検査モードはブロックを使い回さず隔離するので、
    /// 検査モードの `&mut self` の操作はこれを保つ。
    pub closed spec fn words_kept(&self, old: Heap<M>) -> bool {
        forall|w: Word|
            #![trigger old.word_in(w)]
            #![trigger self.word_in(w)]
            old.word_in(w) ==> self.word_in(w)
    }

    /// 読める物体の走査する語は、読める (`field` と `scanned` の約束と同じ事実)。
    pub proof fn lemma_readable_scanned(&self, w: Word, i: int)
        requires
            self.consistent(),
            self.settleable(),
            w.is_ptr_spec(),
            self.readable(w),
            0 <= i < self.count_of(w),
        ensures
            self.readable(self.scanned_word(w, i)),
    {
        let h = w.bits_spec();
        let p = self.core.perm(h);
        assert(self.core.scanned(h, p_first(p) + i));
        self.core.lemma_live_slot(h, p_first(p) + i);
    }

    /// `set_field` の後の状態。i 語目に `v` を書き、`v` の外の参照を辺に移し、前の i 語目の辺を外の参照に移す。
    pub closed spec fn field_set(&self, old: Heap<M>, w: Word, i: int, v: Word) -> bool {
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
        &&& self.core.field_set(old.core, w.bits_spec(), i, v)
    }

    /// `set_raw` の後の状態。i 語目に `v` のビット列を書き、ほかは変えない。
    pub closed spec fn raw_set(&self, old: Heap<M>, w: Word, i: int, v: u64) -> bool {
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
        &&& self.core.slot_changed(old.core, w.bits_spec(), i)
        &&& p_word(self.core.perm(w.bits_spec()), i).bits_spec() == v as usize
        &&& self.core.model == old.core.model
    }

    /// 不死の物体の参照を1つ作る (docs/spec/object-model.md の「不死の物体の数え方」)。速いモードでは何もしない。
    ///
    /// # Safety
    /// `w` は即値か、このヒープか付けた塊の生きている不死の物体 (rc 0) を指す。
    pub unsafe fn acquire_immortal(&mut self, w: Word) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
            old(self).word_in(w),
            !M::CHECKED ==> old(self).settleable() && old(self).readable(w) && (w.is_ptr_spec()
                ==> old(self).rc_value(w) == 0),
        ensures
            final(self).wf(),
            final(self).same_objects(*old(self)),
            old(self).consistent() ==> final(self).consistent(),
            old(self).consistent() && old(self).settleable() && old(self).readable(w) && (
            w.is_ptr_spec() ==> old(self).rc_value(w) == 0) ==> r is Ok,
            r is Err ==> *final(self) == *old(self),
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        proof {
            self.core.lemma_recounted_refl();
        }
        if M::CHECKED && w.is_ptr() {
            let h = self.header_of(w);
            proof {
                self.lemma_checks_pass(w);
            }
            self.checked_live(h)?;
            if self.core.rc_get(h) != 0 {
                return Err(HeapError::NotImmortal);
            }
            if self.foreign_counted(h) {
                return Err(HeapError::CountedImmortal);
            }
            if self.immortal_counted(h) {
                let ghost s0 = *self;
                proof {
                    // 塊の物体は数えないので、数えるのはこのヒープの物体だけである
                    if !self.core.dom().contains(h@.addr) {
                        self.core.lemma_region_at(h@.addr);
                    }
                }
                self.count_immortal(h, true);
                proof {
                    self.lemma_recounted_heap(s0);
                }
                self.stats.rc_increments = self.stats.rc_increments.wrapping_add(1);
            }
        }
        Ok(())
    }

    /// `is_unique`と`is_last`の確かめが通った。物体は読めて、局所の物体は今のworkerのものである。
    pub closed spec fn unique_passes(&self, w: Word) -> bool {
        let h = w.bits_spec();
        w.is_ptr_spec() ==> self.readable(w) && (self.core.rc_of(h) > 0 ==> p_owner(
            self.core.perm(h),
        ) == self.worker)
    }

    /// rc が 1 か。reuse とその場の書き換えに使う。共有、不死、張り付いた数は、この比較でみな偽になる。
    ///
    /// # Safety
    /// `w` は即値か、このヒープか付けた塊の生きている物体を指す。rc が正なら、持ち主は今の worker である。
    pub unsafe fn is_unique(&self, w: Word) -> (r: Result<bool, HeapError>)
        requires
            self.wf(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w) && self.owned(w),
        ensures
            r matches Ok(u) ==> u == (w.is_ptr_spec() && self.rc_value(w) == 1),
            self.consistent() && self.settleable() && self.readable(w) && self.owned(w) ==> r is Ok,
            M::CHECKED ==> (r is Ok <==> self.unique_passes(w)),
    {
        if !w.is_ptr() {
            return Ok(false);
        }
        let h = self.header_of(w);
        proof {
            self.lemma_checks_pass(w);
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        self.checked_live(h)?;
        let rc = self.core.rc_get(h);
        self.checked_owner(h, rc)?;
        Ok(rc == 1)
    }

    /// 手放そうとしている参照が最後のものか (rc が 1 か -1)。フィールドを `dup` せずに受け取ってよいかに使う。
    ///
    /// # Safety
    /// `w` は即値か、このヒープか付けた塊の生きている物体を指す。rc が正なら、持ち主は今の worker である。
    pub unsafe fn is_last(&self, w: Word) -> (r: Result<bool, HeapError>)
        requires
            self.wf(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w) && self.owned(w),
        ensures
            r matches Ok(l) ==> l == (w.is_ptr_spec() && (self.rc_value(w) == 1 || self.rc_value(w)
                == -1)),
            self.consistent() && self.settleable() && self.readable(w) && self.owned(w) ==> r is Ok,
            M::CHECKED ==> (r is Ok <==> self.unique_passes(w)),
    {
        if !w.is_ptr() {
            return Ok(false);
        }
        let h = self.header_of(w);
        proof {
            self.lemma_checks_pass(w);
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        self.checked_live(h)?;
        let last = self.core.rc_last(h);
        if M::CHECKED {
            let rc = self.core.rc_get(h);
            self.checked_owner(h, rc)?;
        }
        Ok(last)
    }

    /// # Safety
    /// `w` はこのヒープか付けた塊の生きている物体を指す。
    #[inline]
    pub unsafe fn meta(&self, w: Word) -> (r: Result<Meta, HeapError>)
        requires
            self.wf(),
            w.is_ptr_spec(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w),
        ensures
            r matches Ok(m) ==> m.bits_spec() == self.meta_of(w),
            self.consistent() && self.settleable() && self.readable(w) ==> r is Ok,
            M::CHECKED ==> (r is Ok <==> self.readable(w)),
    {
        let h = self.header_of(w);
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        self.checked_live(h)?;
        Ok(self.core.meta_get(h))
    }

    /// `w`のページが大きい物体のページなら、そのページを留める。
    /// このタスクが待ちに入った後に走るコードにメモリを貸すためである (docs/spec/object-model.mdの「ページの留め」)。
    /// 即値と小さい物体のページのブロックは`None`を返す。空けた小さいブロックは使い回しから守れないためである。
    /// このヒープ、runのほかのヒープ、付けた塊のブロックを同じように扱う。
    ///
    /// # Safety
    /// `w`は即値か、このヒープか付けた塊の生きている物体を指す。
    pub unsafe fn pin(&self, w: Word) -> (r: Result<Option<PagePin>, HeapError>)
        requires
            self.wf(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w),
        ensures
            self.consistent() && self.settleable() && self.readable(w) ==> r is Ok,
            M::CHECKED && w.is_ptr_spec() ==> (r is Ok <==> self.readable(w)),
    {
        if !w.is_ptr() {
            return Ok(None);
        }
        let h = self.header_of(w);
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        self.checked_live(h)?;
        if !self.core.on_large_page(h) {
            return Ok(None);
        }
        Ok(Some(pin_page(page_of(h).addr())))
    }

    /// 検査モードでは、生存の検査が通ることと、読めることは同じである。構築中の物体は、モデルの構築中の物体だけである。
    proof fn lemma_checked_readable(&self, w: Word)
        requires
            M::CHECKED,
            self.wf(),
            w.is_ptr_spec(),
            self.word_in(w),
        ensures
            self.readable(w) <==> (self.core.state(w.bits_spec()) == BlockState::Live
                || self.core.state(w.bits_spec()) == BlockState::Building),
    {
        reveal(Core::building_wf);
    }

    /// 検査モードで、`set_field` と `set_raw` が書く物体を確かめる。rc が正なら持ち主が今の worker でなければ
    /// `WrongOwner` を、rc が 0 以下で構築中でなければ `NotWritable` を返す。
    // 呼ぶ側は `M::CHECKED` の枝の中で呼ぶ。速いモードでも呼んで中ですぐ戻る形にすると、計測のプログラムで
    // `string_push`、`make_text`、`release` が呼ぶ側に展開されなくなり、`append` の命令の数が2.5倍になったためである
    // (docs/implementation/benchmarks.md の「`eml_heap` のインライン化」)
    #[inline]
    fn checked_unshared(&self, w: Word, h: *mut Header) -> (r: Result<(), HeapError>)
        requires
            M::CHECKED,
            self.wf(),
            w.is_ptr_spec(),
            self.core.word_ok(w),
            h@.addr == w.bits_spec(),
            h == self.core.block(h@.addr),
            self.core.state(h@.addr) == BlockState::Live || self.core.state(h@.addr)
                == BlockState::Building,
        ensures
            r is Ok ==> self.unshared(w),
            r is Ok ==> (self.core.rc_of(h@.addr) > 0 ==> p_owner(self.core.perm(h@.addr))
                == self.worker),
            self.consistent() && self.writable(w) && self.owned(w) ==> r is Ok,
            self.core.rc_of(h@.addr) > 0 && p_owner(self.core.perm(h@.addr)) == self.worker
                ==> r is Ok,
            self.core.rc_of(h@.addr) <= 0 && w.bits_spec() == self.building ==> r is Ok,
    {
        let rc = self.core.rc_get(h);
        proof {
            reveal(Core::building_wf);
            self.lemma_checks_pass(w);
        }
        // 構築中の物体は一度に1つまでなので、番地と比べれば構築中かが分かる。rc 0 以下の構築中の物体は、
        // `alloc_immortal` が作ったものだけである
        if rc <= 0 && w.bits() != self.building {
            return Err(HeapError::NotWritable);
        }
        self.checked_owner(h, rc)
    }

    /// i が走査する語の物理的な添字でなければ `OutOfBounds` を返す。速いモードでは何も確かめない。
    #[inline]
    fn scanned_check(&self, h: *mut Header, i: usize) -> (r: Result<(), HeapError>)
        requires
            self.core.sound(),
            self.core.has(h@.addr),
            h == self.core.block(h@.addr),
            self.core.state(h@.addr) != BlockState::Freed,
        ensures
            !M::CHECKED ==> r is Ok,
            r is Ok && M::CHECKED ==> self.core.scanned(h@.addr, i as int),
            self.core.scanned(h@.addr, i as int) ==> r is Ok,
    {
        if M::CHECKED {
            let (first, n) = self.core.scan_get(h);
            if i < first || i - first >= n {
                return Err(HeapError::OutOfBounds);
            }
        }
        Ok(())
    }

    /// i が生の語の物理的な添字でなければ `OutOfBounds` を、物体のペイロードが不透明なら `WrongKind` を返す。速いモードでは何も
    /// 確かめない。
    #[inline]
    fn raw_check(&self, h: *mut Header, i: usize) -> (r: Result<(), HeapError>)
        requires
            self.core.sound(),
            self.core.has(h@.addr),
            h == self.core.block(h@.addr),
            self.core.state(h@.addr) != BlockState::Freed,
        ensures
            !M::CHECKED ==> r is Ok,
            r is Ok && M::CHECKED ==> {
                let p = self.core.perm(h@.addr);
                &&& !self.core.kind(h@.addr).opaque_spec()
                &&& p_first(p) + p_count(p) <= i < self.core.cap(h@.addr)
            },
            ({
                let p = self.core.perm(h@.addr);
                &&& !self.core.kind(h@.addr).opaque_spec()
                &&& p_first(p) + p_count(p) <= i < self.core.cap(h@.addr)
            }) ==> r is Ok,
    {
        if M::CHECKED {
            if self.core.meta_get(h).kind().opaque() {
                return Err(HeapError::WrongKind);
            }
            let (first, n) = self.core.scan_get(h);
            let cap = self.core.cap_get(h);
            if i < first + n || i >= cap {
                return Err(HeapError::OutOfBounds);
            }
        }
        Ok(())
    }

    /// ペイロードの物理的な i 語目を読む。
    ///
    /// # Safety
    /// `w` はこのヒープか付けた塊の生きている物体を指し、i 語目はペイロードの中の走査する語である。
    #[inline]
    pub unsafe fn field(&self, w: Word, i: usize) -> (r: Result<Word, HeapError>)
        requires
            self.wf(),
            self.safe_settleable(),
            w.is_ptr_spec(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w) && self.scanned_at(w, i as int),
        ensures
            r matches Ok(v) ==> v == self.word_at(w, i as int) && self.word_in(v),
            self.consistent() && self.settleable() && self.readable(w) && self.scanned_at(
                w,
                i as int,
            ) ==> r is Ok,
            r matches Ok(v) ==> (self.consistent() && self.settleable() && self.readable(w)
                ==> self.readable(v)),
            M::CHECKED ==> (r is Ok <==> self.readable(w) && self.scanned_at(w, i as int)),
    {
        let h = self.header_of(w);
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        self.checked_live(h)?;
        self.scanned_check(h, i)?;
        proof {
            if self.consistent() && self.settleable() && self.readable(w) && self.scanned_at(
                w,
                i as int,
            ) {
                self.core.lemma_live_slot(h@.addr, i as int);
            }
            if M::CHECKED {
                self.core.lemma_safe_live_slot(h@.addr, i as int);
            }
        }
        Ok(self.core.slot_get(h, i))
    }

    /// 番地`a`が入るブロックを指す語と、`a`が指すペイロードの物理の添字`p`を返す (docs/spec/object-model.mdの
    /// 「ページの表」)。速いモードでは、表を引かずに`UnknownPage`を返す。`Control`はモードを持たないので、速いヒープが
    /// 検査モードのヒープと`Control`を分け合うことがあり、そのとき表には前置きのあるブロックのページがある。検査モード
    /// では、`a`のページが表になければ`UnknownPage`を、`a`がブロックのペイロードの語の頭でなければ`NotASlot`を返す。
    /// ブロックが生きているか、持ち主、種類、添字の範囲は確かめない。返した語で`meta`、`is_unique`、`field`などを呼んで
    /// 確かめる。
    ///
    /// # Safety
    /// `a`のページがこのヒープの`Control`に登録されていれば、ページの形が`a`に割り当てるブロックは、この`Control`の
    /// ヒープが切り出したもので、その切り出しはこの呼び出しよりhappens-beforeの辺で先に順序づく。呼び出しの間、この
    /// `Control`のヒープはどれも落ちず、凍結もされない。
    pub unsafe fn block_at(&self, a: usize) -> (r: Result<(Word, usize), HeapError>)
        requires
            self.wf(),
        ensures
            r matches Ok((w, p)) ==> w.is_ptr_spec() && self.word_in(w) && w.bits_spec()
                + slot_offset_spec(p as int) == a,
    {
        if !M::CHECKED {
            return Err(HeapError::UnknownPage);
        }
        let w = match carved_word(&self.core, a) {
            Some(w) => w,
            None => return Err(HeapError::UnknownPage),
        };
        let h = w.bits();
        if !w.is_ptr() || a < h || !(a - h).is_multiple_of(WORD_BYTES) || (a - h) / WORD_BYTES
            < HEADER_WORDS {
            return Err(HeapError::NotASlot);
        }
        let p = (a - h) / WORD_BYTES - HEADER_WORDS;
        proof {
            assert(WORD_BYTES * ((a - h) / WORD_BYTES as int) == a - h) by (nonlinear_arith)
                requires
                    (a - h) % 8 == 0,
                    a >= h,
            ;
        }
        Ok((w, p))
    }

    /// ペイロードの物理的な i 語目を書く。参照の数は変えない (所有の受け渡しは呼ぶ側が決める)。
    ///
    /// # Safety
    /// `w` はこのヒープの生きている物体を指し、i 語目はペイロードの中の走査する語で、ほかのスレッドはその物体を読めない。
    /// `v` は即値か、このヒープか付けた塊の生きている物体を指し、呼ぶ側がその参照を1つ持つ。その参照は `w` の i 語目に
    /// 移る。rc が正なら、持ち主は今の worker である。
    // 汎用の関数の実体は、使う側のバイナリの codegen unit の1つにしかできず、ほかの unit からは展開できない。
    // `#[inline]` で unit ごとに写しを作らせる。付けないと、`Ctx` を同じバイナリで使ったときに `map-reuse` と `append` の
    // 命令の数が倍ほどになった。`field`、`string_push`、`push_unchecked`、`release_unkept` と、`perform` の道で
    // `Ctx` が呼ぶ `meta` と `scanned` も同じ理由で付ける (docs/implementation/benchmarks.md の「`eml_heap` のインライン化」)
    #[inline]
    pub unsafe fn set_field(&mut self, w: Word, i: usize, v: Word) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
            w.is_ptr_spec(),
            old(self).word_in(w),
            old(self).word_in(v),
            !M::CHECKED ==> old(self).writable(w) && old(self).holds(v) && old(self).scanned_at(
                w,
                i as int,
            ) && old(self).owned(w),
        ensures
            final(self).wf(),
            r is Err ==> *final(self) == *old(self),
            r is Ok ==> old(self).unshared(w),
            r is Ok ==> final(self).field_set(*old(self), w, i as int, v),
            M::CHECKED ==> final(self).words_kept(*old(self)),
            old(self).consistent() && old(self).writable(w) && old(self).holds(v) && old(
                self,
            ).scanned_at(w, i as int) && old(self).owned(w) ==> r is Ok && final(self).consistent(),
            M::CHECKED && old(self).set_passes(w, i as int) ==> r is Ok,
            M::CHECKED && old(self).immortal_set_passes(w, i as int) ==> r is Ok,
            M::CHECKED ==> (r is Ok <==> old(self).store_passes(w) && old(self).scanned_at(
                w,
                i as int,
            )),
            M::CHECKED && r is Ok ==> final(self).store_passes(w) && final(self).scanned_at(
                w,
                i as int,
            ),
    {
        proof {
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        let h = self.header_of(w);
        let ghost c = self.consistent() && self.writable(w) && self.holds(v) && self.scanned_at(
            w,
            i as int,
        ) && self.owned(w);
        proof {
            self.lemma_checks_pass(w);
            if M::CHECKED && self.immortal_set_passes(w, i as int) {
                reveal(Core::building_wf);
            }
        }
        self.checked_live(h)?;
        self.scanned_check(h, i)?;
        if M::CHECKED {
            self.checked_unshared(w, h)?;
        }
        let ghost s0 = self.core;
        proof {
            s0.lemma_shape(h@.addr);
            // 書き込める物体 (`unshared`) は、rc 0 の塊の物体でない
            if !s0.dom().contains(h@.addr) {
                s0.lemma_region_at(h@.addr);
            }
            if c {
                s0.lemma_at(h@.addr);
                s0.lemma_view_indeg();
            }
        }
        self.core.slot_put(h, i, v);
        proof {
            self.core.model = Ghost(
                Model {
                    edges: field_edges(s0.model@.edges, h@.addr, i as int, v),
                    written: if s0.state(h@.addr) == BlockState::Building {
                        s0.model@.written.insert(
                            h@.addr,
                            s0.model@.written[h@.addr].insert(i as int),
                        )
                    } else {
                        s0.model@.written
                    },
                    kept: s0.model@.kept.remove((h@.addr, i as int)),
                    ..s0.model@
                },
            );
            if c {
                self.core.lemma_field_set(s0, h@.addr, i as int, v);
                assert(self.core.perms@[self.dummy.bits_spec()]
                    == s0.perms@[self.dummy.bits_spec()]);
            }
            if M::CHECKED {
                assert(self.core.word_ok(v) == s0.word_ok(v));
                self.core.lemma_safe_slot_set(s0, h@.addr, i as int);
            }
        }
        Ok(())
    }

    /// # Safety
    /// `w` はこのヒープか付けた塊の生きている物体を指し、i 語目はペイロードの中の生の語で、すでに書いてある。
    /// `alloc_data` は生の語を書かず、新しいページのメモリは初期化されていないので、書く前に読むと未初期化の読み込みに
    /// なる。この条件は検査モードも確かめない。
    pub unsafe fn raw(&self, w: Word, i: usize) -> (r: Result<u64, HeapError>)
        requires
            self.wf(),
            w.is_ptr_spec(),
            self.word_in(w),
            self.written_at(w, i as int),
            !M::CHECKED ==> self.settleable() && self.readable(w) && self.raw_at(w, i as int),
        ensures
            r matches Ok(x) ==> x == self.word_at(w, i as int).bits_spec() as u64,
            self.consistent() && self.settleable() && self.readable(w) && self.raw_at(w, i as int)
                ==> r is Ok,
            M::CHECKED ==> (r is Ok <==> self.readable(w) && self.raw_at(w, i as int)),
    {
        let h = self.header_of(w);
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        self.checked_live(h)?;
        self.raw_check(h, i)?;
        let x = self.core.slot_get(h, i);
        Ok(x.bits() as u64)
    }

    /// # Safety
    /// `w` はこのヒープの生きている物体を指し、i 語目はペイロードの中の生の語で、ほかのスレッドはその物体を読めない。
    /// rc が正なら、持ち主は今の worker である。
    pub unsafe fn set_raw(&mut self, w: Word, i: usize, v: u64) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
            w.is_ptr_spec(),
            old(self).word_in(w),
            !M::CHECKED ==> old(self).writable(w) && old(self).raw_at(w, i as int) && old(
                self,
            ).owned(w),
        ensures
            final(self).wf(),
            r is Err ==> *final(self) == *old(self),
            r is Ok ==> old(self).unshared(w),
            r is Ok ==> final(self).raw_set(*old(self), w, i as int, v),
            M::CHECKED ==> final(self).words_kept(*old(self)),
            old(self).consistent() && old(self).writable(w) && old(self).raw_at(w, i as int) && old(
                self,
            ).owned(w) ==> r is Ok && final(self).consistent(),
            M::CHECKED ==> (r is Ok <==> old(self).store_passes(w) && old(self).raw_at(
                w,
                i as int,
            )),
            M::CHECKED && r is Ok ==> final(self).store_passes(w) && final(self).raw_at(
                w,
                i as int,
            ),
    {
        proof {
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        let h = self.header_of(w);
        let ghost c = self.consistent() && self.writable(w) && self.raw_at(w, i as int)
            && self.owned(w);
        proof {
            self.lemma_checks_pass(w);
        }
        self.checked_live(h)?;
        self.raw_check(h, i)?;
        if M::CHECKED {
            self.checked_unshared(w, h)?;
        }
        let ghost s0 = self.core;
        proof {
            s0.lemma_shape(h@.addr);
            // 書き込める物体 (`unshared`) は、rc 0 の塊の物体でない
            if !s0.dom().contains(h@.addr) {
                s0.lemma_region_at(h@.addr);
            }
        }
        self.core.slot_put(h, i, Word::from_bits(v as usize));
        proof {
            if c {
                self.core.lemma_raw_set(s0, h@.addr, i as int);
                assert(self.core.perms@[self.dummy.bits_spec()]
                    == s0.perms@[self.dummy.bits_spec()]);
            }
            if M::CHECKED {
                self.core.lemma_safe_slot_set(s0, h@.addr, i as int);
            }
        }
        Ok(())
    }

    /// 走査する語の数。形を知らない処理が使う。
    ///
    /// # Safety
    /// `w` はこのヒープか付けた塊の生きている物体を指す。
    pub unsafe fn scanned_len(&self, w: Word) -> (r: Result<usize, HeapError>)
        requires
            self.wf(),
            self.safe_settleable(),
            w.is_ptr_spec(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w),
        ensures
            r matches Ok(n) ==> n == self.count_of(w),
            self.consistent() && self.settleable() && self.readable(w) ==> r is Ok,
    {
        let h = self.header_of(w);
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
        }
        self.checked_live(h)?;
        proof {
            if M::CHECKED {
                self.core.lemma_safe_live_block(h@.addr);
            }
        }
        let (_, n) = self.core.scan_get(h);
        Ok(n)
    }

    /// 走査する語の i 番目を読む。`scan` が 255 のときの数の語と、種類の走査の始まりを考える。
    ///
    /// # Safety
    /// `w` はこのヒープか付けた塊の生きている物体を指し、i は `scanned_len(w)` より小さい。
    #[inline]
    pub unsafe fn scanned(&self, w: Word, i: usize) -> (r: Result<Word, HeapError>)
        requires
            self.wf(),
            self.safe_settleable(),
            w.is_ptr_spec(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w) && i < self.count_of(w),
        ensures
            r matches Ok(v) ==> v == self.scanned_word(w, i as int) && self.word_in(v),
            self.consistent() && self.settleable() && self.readable(w) && i < self.count_of(w)
                ==> r is Ok,
            r matches Ok(v) ==> (self.consistent() && self.settleable() && self.readable(w)
                ==> self.readable(v)),
            M::CHECKED ==> (r is Ok <==> self.readable(w) && i < self.count_of(w)),
    {
        let h = self.header_of(w);
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        self.checked_live(h)?;
        let (first, n) = self.core.scan_get(h);
        if M::CHECKED && i >= n {
            return Err(HeapError::OutOfBounds);
        }
        proof {
            if self.consistent() && self.settleable() && self.readable(w) && i < self.count_of(w) {
                self.core.lemma_live_slot(h@.addr, (first + i) as int);
            }
            if M::CHECKED {
                self.core.lemma_safe_live_slot(h@.addr, (first + i) as int);
            }
        }
        Ok(self.core.slot_get(h, first + i))
    }

    /// 使っているメモリのバイト数 (docs/spec/object-model.md の「確保と解放」)。検査モードでは隔離したブロックを引く。
    pub fn bytes_in_use(&self) -> usize {
        // 隔離したブロックは確保したページの一部なので、引き算は桁を下回らない。この関係はまだ証明していないので、
        // 下回ったら 0 にする
        self.core.pages.bytes().saturating_sub(self.quarantined)
    }

    /// OS から取ったページのバイト数。`bytes_in_use` と違って検査モードでも隔離したブロックを引かないので、テストで
    /// `Control` の数と比べられる。
    #[cfg(test)]
    pub(crate) fn bytes_in_use_pages(&self) -> usize {
        self.core.pages.bytes()
    }

    /// `T` の値を持つ `Foreign` の物体を作る。値の破棄処理は、物体を空けるときか `Heap` を落とすときに1回だけ呼ぶ。
    pub fn alloc_foreign<T: Send + 'static>(&mut self, value: T, lin: bool) -> (w: Word)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            !M::CHECKED ==> old(self).settleable(),
        ensures
            final(self).made(*old(self), w),
            final(self).kind_of(w) == Kind::Foreign,
            final(self).lin_of(w) == lin,
            final(self).owned(w),
            final(self).grew(*old(self), w),
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        let n = foreign::value_words::<T>();
        self.settle();
        let ghost s1 = *self;
        let (h, Tracked(perm)) = self.alloc_header(1 + n, 1, Meta::new(0, 0, Kind::Foreign, lin));
        let tracked mut perm = perm;
        proof {
            self.core.pages.lemma_block_bounds(h@.addr);
        }
        let cap = self.core.pages.cap_of(h);
        foreign::write(h, cap, value, Tracked(&mut perm));
        let ghost mid = self.core;
        proof {
            check::lemma_alive_code();
            let c = self.core;
            let a = h@.addr;
            assert(perm.wf(c.block(a), c.cap(a), c.checked()));
            assert(perm.prefix matches Some(q) ==> q.first.is_init() && q.state.is_init());
            assert(perm.prefix is Some ==> p_code(perm) == state_code(BlockState::Live));
            assert(perm.prefix is Some && perm.rc.value() > 0 ==> p_owner(perm) == self.worker);
            assert(bits_wf(p_meta(perm)));
            assert(p_kind(perm) != Kind::Free);
            assert(p_first(perm) + p_count(perm) <= c.cap(a));
            assert(c.perm_wf(perm, a, BlockState::Live, Set::empty(), self.worker));
        }
        self.core.publish(Ghost(h), Tracked(perm), Ghost(BlockState::Live), Ghost(self.worker));
        let w = Word::from_ptr(h);
        proof {
            if old(self).consistent() && old(self).settleable() {
                self.lemma_dummy_kept(s1);
                self.core.lemma_frame_chain(mid, s1.core, old(self).core);
            } else {
                self.lemma_published_safe(s1);
            }
            crate::word::lemma_aligned_is_ptr(h@.addr);
            assert forall|b: usize|
                #![trigger old(self).core.has(b)]
                old(self).core.has(b) && old(self).core.settled_state(b)
                    == BlockState::Live implies self.grown_block(*old(self), b) by {
                assert(s1.core.has(b));
                assert(b != h@.addr);
            }
        }
        w
    }

    /// `Foreign` の物体の Rust の値の位置。物体が `Foreign` でないか、値が `T` でなければ `WrongKind` を返す。この照らし
    /// 合わせは、速いモードでも行う (docs/spec/object-model.md の「核の操作」)。
    ///
    /// # Safety
    /// `w` はこのヒープか付けた塊の生きている物体を指す。
    pub unsafe fn foreign<T: 'static>(&self, w: Word) -> (r: Result<*mut T, HeapError>)
        requires
            self.wf(),
            w.is_ptr_spec(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w),
        ensures
            r is Err ==> M::CHECKED || r == Err::<*mut T, HeapError>(HeapError::WrongKind),
    {
        let h = self.header_of(w);
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
        }
        self.checked_live(h)?;
        if self.core.meta_get(h).kind() != Kind::Foreign {
            return Err(HeapError::WrongKind);
        }
        let tracked p = self.core.tracked_perm(h@.addr);
        match foreign::value::<T>(h, Tracked(p)) {
            Some(v) => Ok(v),
            None => Err(HeapError::WrongKind),
        }
    }

    /// 書き換えるために `Foreign` の値を借りる。`Ctx::handle_read` が、ハンドルの読み (`FileIn.read_all`、`Stdin.read_line` など) で読み手を
    /// 進めるために使う。検査モードは、読めなければ `UseAfterFree` を、rc が 1 でなければ (共有の負の rc も) `NotUnique` を、持ち主が
    /// 今の worker でなければ `WrongOwner` を返す。型の照らし合わせは `foreign` と同じく速いモードでも行う。
    ///
    /// # Safety
    ///
    /// 速いモードでは、`w` が読める物体で、局所で rc が 1 で、今の worker が持つことを前提にする。返したポインタは、
    /// 次にこの物体の参照を手放すか、ほかの参照を作るまでの間だけ使える。
    pub unsafe fn foreign_unique<T: 'static>(&self, w: Word) -> (r: Result<*mut T, HeapError>)
        requires
            self.wf(),
            w.is_ptr_spec(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w) && self.owned(w) && self.rc_value(
                w,
            ) == 1,
        ensures
            r is Err ==> M::CHECKED || r == Err::<*mut T, HeapError>(HeapError::WrongKind),
    {
        if M::CHECKED {
            let h = self.header_of(w);
            self.checked_live(h)?;
            let rc = self.core.rc_get(h);
            if rc != 1 {
                return Err(HeapError::NotUnique);
            }
            self.checked_owner(h, rc)?;
        }
        unsafe { self.foreign(w) }
    }

    /// `Foreign`の値を移して取り出す。箱は生きたままで、破棄処理は何もしなくなり、`foreign`は`WrongKind`を返す。
    /// 呼ぶ側は、その後で参照を手放す (docs/spec/object-model.mdの「核の操作」)。検査モードの誤りは`foreign_unique`
    /// と同じである。
    ///
    /// # Safety
    ///
    /// `foreign_unique`と同じである。
    pub unsafe fn foreign_take<T: Send + 'static>(&self, w: Word) -> (r: Result<T, HeapError>)
        requires
            self.wf(),
            w.is_ptr_spec(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w) && self.owned(w) && self.rc_value(
                w,
            ) == 1,
        ensures
            r is Err ==> M::CHECKED || r == Err::<T, HeapError>(HeapError::WrongKind),
    {
        let h = self.header_of(w);
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
        }
        self.checked_live(h)?;
        if M::CHECKED {
            let rc = self.core.rc_get(h);
            if rc != 1 {
                return Err(HeapError::NotUnique);
            }
            self.checked_owner(h, rc)?;
        }
        if self.core.meta_get(h).kind() != Kind::Foreign {
            return Err(HeapError::WrongKind);
        }
        let tracked p = self.core.tracked_perm(h@.addr);
        match foreign::take::<T>(h, Tracked(p)) {
            Some(v) => Ok(v),
            None => Err(HeapError::WrongKind),
        }
    }

    /// `set_lin` の後の状態。`w` の物体の `meta` の `lin` ビットだけが `lin` になり、ほかは変わらない。
    pub closed spec fn relinked(&self, old: Heap<M>, w: Word, lin: bool) -> bool {
        let h = w.bits_spec();
        &&& self.dummy == old.dummy
        &&& self.region == old.region
        &&& self.worker == old.worker
        &&& self.tokens == old.tokens
        &&& self.building == old.building
        &&& w.is_ptr_spec()
        &&& old.core.dom().contains(h)
        &&& old.core.state(h) == BlockState::Live
        &&& old.core.model@.building is None
        &&& self.core.meta_changed(old.core, h)
        &&& bits_wf(self.core.meta_bits(h))
        &&& bits_lin(self.core.meta_bits(h)) == lin
        &&& bits_tag(self.core.meta_bits(h)) == bits_tag(old.core.meta_bits(h))
        &&& bits_scan(self.core.meta_bits(h)) == bits_scan(old.core.meta_bits(h))
        &&& bits_kind(self.core.meta_bits(h)) == bits_kind(old.core.meta_bits(h))
    }

    /// 一意な `Data` か `Raw` の物体の `lin` ビットを `lin` にする。tag、scan、種類、rc は変えない。`MutArray.freeze` と
    /// `Array.thaw` が、物体を写さずに `Array` と `MutArray` を行き来するのに使う (docs/spec/object-model.md の「配列」)。
    /// 一意な物体はほかの物体から辺で指されず、ほかのスレッドも読めないので、`lin` ビットを変えても誰の前提も崩れない。
    ///
    /// # Safety
    /// `w` はこのヒープか付けた塊の生きている物体を指す。速いモードでは、`w` は `Data` か `Raw` の物体で、rc が 1 で、
    /// 持ち主は今の worker である (検査モードは確かめ、`Data` でも `Raw` でもなければ `WrongKind` を、rc が 1 でなければ `NotUnique` を返す)。
    pub unsafe fn set_lin(&mut self, w: Word, lin: bool) -> (r: Result<(), HeapError>)
        requires
            old(self).wf(),
            old(self).safe_settleable(),
            w.is_ptr_spec(),
            old(self).word_in(w),
            !M::CHECKED ==> old(self).settleable() && old(self).readable(w) && (old(self).kind_of(w)
                == Kind::Data || old(self).kind_of(w) == Kind::Raw) && old(self).rc_value(w) == 1
                && old(self).owned(w),
        ensures
            final(self).wf(),
            final(self).settled(),
            r is Err ==> *final(self) == old(self).settled_heap(),
            !M::CHECKED ==> r is Ok,
            old(self).consistent() && old(self).settleable() && old(self).readable(w) && (old(
                self,
            ).kind_of(w) == Kind::Data || old(self).kind_of(w) == Kind::Raw) && old(self).rc_value(
                w,
            ) == 1 && old(self).owned(w) ==> r is Ok,
            r is Ok ==> final(self).relinked(old(self).settled_heap(), w, lin),
            r is Ok && old(self).consistent() && old(self).settleable()
                ==> final(self).consistent(),
            M::CHECKED ==> final(self).words_kept(*old(self)),
    {
        let ghost c = self.consistent() && self.settleable() && self.readable(w) && (self.kind_of(w)
            == Kind::Data || self.kind_of(w) == Kind::Raw) && self.rc_value(w) == 1 && self.owned(
            w,
        );
        let ghost c0 = self.consistent() && self.settleable();
        self.settle();
        let ghost s1 = *self;
        let h = self.header_of(w);
        proof {
            self.lemma_checks_pass(w);
            reveal(Core::building_wf);
        }
        self.checked_live(h)?;
        let m = self.core.meta_get(h);
        if M::CHECKED {
            if !matches!(m.kind(), Kind::Data | Kind::Raw) {
                return Err(HeapError::WrongKind);
            }
            let rc = self.core.rc_get(h);
            if rc != 1 {
                return Err(HeapError::NotUnique);
            }
            self.checked_owner(h, rc)?;
        }
        proof {
            if c {
                old(self).core.lemma_settled_view();
            }
            assert(self.core.rc_of(h@.addr) == 1);
            if !self.core.dom().contains(h@.addr) {
                self.core.lemma_region_at(h@.addr);
            }
            assert(self.core.state(h@.addr) == BlockState::Live);
        }
        let ghost s0 = self.core;
        self.core.meta_put(h, m.with_lin(lin));
        proof {
            m.lemma_fields();
            self.core.lemma_meta_set(s0, h@.addr);
            let d = self.dummy.bits_spec();
            if self.core.dom().contains(d) && d != h@.addr {
                assert(self.core.perms@[d] == s0.perms@[d]);
            }
            if c0 {
                assert(self.core.quiet());
                assert(self.dummy_wf());
            }
        }
        Ok(())
    }

    /// `tobj` の `Int` を読む。即値なら右シフトし、物体なら `BigInt` の中身を読む。
    ///
    /// # Safety
    /// `w` は即値か、このヒープか付けた塊の生きている `BigInt` の物体 (ダミーを含む) を指す。
    pub unsafe fn unbox_int(&self, w: Word) -> (r: Result<i64, HeapError>)
        requires
            self.wf(),
            self.safe_settleable(),
            w.is_imm_spec() || w.is_ptr_spec(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w) && (w.is_ptr_spec()
                ==> self.kind_of(w) == Kind::BigInt),
        ensures
            r matches Ok(n) ==> n == self.int_value(w),
            self.consistent() && self.settleable() && self.readable(w) && (w.is_ptr_spec()
                ==> self.kind_of(w) == Kind::BigInt) ==> r is Ok,
            M::CHECKED && w.is_ptr_spec() ==> (r is Ok <==> self.readable(w) && self.kind_of(w)
                == Kind::BigInt),
    {
        if w.is_imm() {
            return Ok(w.imm_value());
        }
        let h = self.header_of(w);
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        self.checked_live(h)?;
        if M::CHECKED && !matches!(self.core.meta_get(h).kind(), Kind::BigInt) {
            return Err(HeapError::WrongKind);
        }
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_live_block(h@.addr);
            }
            if M::CHECKED {
                self.core.lemma_safe_live_block(h@.addr);
            }
        }
        let x = self.core.slot_get(h, BOX_VALUE_WORD);
        Ok(x.bits() as i64)
    }

    /// `tobj` の `Float` のビット列を読む。yield の間に返るダミー (値 0 の `BigInt`) も受け、ビット列 0 (`0.0`) を
    /// 読む。呼び出し元はダミーの値を使わずに捨てる (docs/spec/object-model.md の「ダミーの値」)。
    ///
    /// # Safety
    /// `w` は、このヒープか付けた塊の生きている `Float` の物体か、ダミーを指す。
    pub unsafe fn unbox_float(&self, w: Word) -> (r: Result<u64, HeapError>)
        requires
            self.wf(),
            self.safe_settleable(),
            w.is_ptr_spec(),
            self.word_in(w),
            !M::CHECKED ==> self.settleable() && self.readable(w) && (self.kind_of(w) == Kind::Float
                || w == self.dummy_word()),
        ensures
            r matches Ok(b) ==> b == self.float_bits(w),
            self.consistent() && self.settleable() && self.readable(w) && (self.kind_of(w)
                == Kind::Float || w == self.dummy_word()) ==> r is Ok,
            M::CHECKED ==> (r is Ok <==> self.readable(w) && (self.kind_of(w) == Kind::Float
                || self.kind_of(w) == Kind::BigInt && w.bits_spec()
                == self.dummy_word().bits_spec())),
    {
        let h = self.header_of(w);
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_readable(w);
            }
            if M::CHECKED {
                self.lemma_checked_readable(w);
            }
        }
        self.checked_live(h)?;
        if M::CHECKED {
            let kind = self.core.meta_get(h).kind();
            let dummy = matches!(kind, Kind::BigInt) && w.bits() == self.dummy.bits();
            if !matches!(kind, Kind::Float) && !dummy {
                return Err(HeapError::WrongKind);
            }
        }
        proof {
            if self.consistent() && self.settleable() && self.readable(w) {
                self.core.lemma_live_block(h@.addr);
            }
            if M::CHECKED {
                self.core.lemma_safe_live_block(h@.addr);
            }
        }
        let x = self.core.slot_get(h, BOX_VALUE_WORD);
        Ok(x.bits() as u64)
    }
}

} // verus!

// Rustは`Heap`の欄の順を決めないので、欄`work`のオフセットが16の倍数であることを、どちらのモードでもここで確かめる
// (docs/implementation/benchmarks.mdの「`eml_heap`のインライン化」)
#[cfg(target_arch = "aarch64")]
const _: () = assert!(std::mem::offset_of!(Heap<crate::Fast>, work).is_multiple_of(16));
#[cfg(target_arch = "aarch64")]
const _: () = assert!(std::mem::offset_of!(Heap<crate::Checked>, work).is_multiple_of(16));
