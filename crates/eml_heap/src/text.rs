//! 文字列とバイト列の中身 (docs/spec/object-model.mdの「バイト列と文字列」)。Verusの権限は語の単位で、語の中のバイトの
//! 位置を扱わないので、`&[u8]`で読み書きする4つの関数 (`write_bytes`、`write_byte`、`bytes`、`bytes_ptr`) と、外の
//! 書き手 (I/Oのdriverとカーネル) に長さの後ろの空きを貸す2つの関数 (`bytes_lend`、`bytes_commit`) は信頼の一覧の
//! T10である。どれも`String`か`Bytes`のブロックの権限を受け、`BODY_FIRST`の語から始まる容量 (`body_room`) の中だけを
//! 読み書きし、長さの語 (`BODY_LENGTH_WORD`) は書かない。メモリのバイト列は、いつも権限のghostのバイト列`text`に
//! 等しい。この約束は、権限が渡したポインタの`String`か`Bytes`のブロックのものであるとき (`BlockPerm::holds_body`)
//! に限る。ghostのバイト列を変えるのは、ここの`write_bytes`、`write_byte`、`bytes_commit`、確保のたびに列を空にする
//! `BlockPerm::clear_text`、列を前の部分に縮める`BlockPerm::truncate_text`だけである。
//! `str`で読み書きする`write_text`、`text`、`text_ptr`は、vstdの`str::as_bytes`と`str::from_utf8_unchecked`の
//! 約束を使って、この4つの上に検証して書く。

use crate::layout::{BODY_FIRST, body_room};
#[cfg(verus_only)]
use crate::layout::{BODY_LENGTH_WORD, body_room_spec};
use crate::meta::{BlockPerm, Header, slot_ptr};
use vstd::prelude::*;
#[cfg(verus_only)]
use vstd::string::StringSliceAdditionalSpecFns;
#[cfg(verus_only)]
use vstd::utf8::valid_utf8;

verus! {

/// カーネルとプールのスレッドが読み書きする記憶。貸す側のスレッドで作り、driverを持つスレッドと、そのdriverのプールの
/// スレッドで使うので`Send`である。番地を持つだけで、生かし続ける責めは持たない。その責めは`new`の約束が負う。
/// `cap == 0`は記憶がないことを表し、`ptr`は任意の番地で、読みも書きもしない。`Op::Read`ではバイトは初期化されて
/// いなくてよく、driverはポインタを通して書き、そのバイトへの参照を作らない。作れるのは`unsafe fn new`だけなので、
/// 安全なコードはdriverに好きな番地を読み書きさせられない (docs/spec/io.mdの「時計と driver」)。
#[derive(Clone, Copy)]
pub struct RawBuf {
    pub(crate) ptr: *mut u8,
    pub(crate) cap: usize,
}

impl RawBuf {
    /// 貸す記憶のバイト数。
    pub closed spec fn cap_spec(self) -> usize {
        self.cap
    }

    /// `ptr`から`cap`バイトを貸す。
    ///
    /// # Safety
    /// `cap == 0`なら、`ptr`はnullも含む任意の番地でよく、何もそれを通して読まず、書かず、参照を作らない。そうでなければ、
    /// `ptr`は1つの確保の`cap`バイトを指し、呼ぶ側はこの値とその写しとその一部 (`head`、`tail`) について次を約束する。
    /// - 渡す先。呼ぶ側はこの値をdriverにだけ渡す。`IoDriver::submit`に渡す`Op::Read`か`Op::Write`の`buf`として渡すか、
    ///   driverの中で、そのdriver自身のbackendに渡す。この約束の外でこの値を出しうるコードには届かない。
    /// - 期間。そのバイトは、この値で始めたどの操作も終わるまで、確保されたまま動かない。`submit`に渡した操作が
    ///   終わるのは、`submit`が`Submit::Done`を返したとき、その完了を`completions`から取り出したとき、`pending()`を0に
    ///   した`quiesce`が戻ったとき、driverを落としたときである。backendに直に渡した操作は、backendがその結果を
    ///   知らせたときに終わる。
    /// - ほかに触れるもの。それまで、driverのほかには何もそのバイトを書かない。`Op::Read`が持つ間はほかの何も読まず、
    ///   バイトは初期化されていなくてよい。`Op::Write`のバイトは初期化されている。
    ///
    /// (docs/spec/lir.mdの「エンジンの約束」のR-8)
    #[inline]
    pub unsafe fn new(ptr: *mut u8, cap: usize) -> (r: RawBuf)
        ensures
            r.cap_spec() == cap,
    {
        RawBuf { ptr, cap }
    }

    #[inline]
    pub fn ptr(self) -> *mut u8 {
        self.ptr
    }

    #[inline]
    pub fn cap(self) -> (r: usize)
        ensures
            r == self.cap_spec(),
    {
        self.cap
    }

    /// 前の`min(n, cap)`バイト。
    #[inline]
    pub fn head(self, n: usize) -> (r: RawBuf)
        ensures
            r.cap_spec() == if n < self.cap_spec() {
                n
            } else {
                self.cap_spec()
            },
    {
        let cap = if n < self.cap {
            n
        } else {
            self.cap
        };
        RawBuf { ptr: self.ptr, cap }
    }
}

/// `h` のペイロードの `at` バイト目 (長さの語の後ろから数える) から `b` を写す。`at` は今の ghost のバイト列の
/// 長さで、写した後の ghost のバイト列は連結になる。長さの語と、ほかの欄は書かない。
#[verifier::external_body]
#[inline]
pub(crate) fn write_bytes(
    h: *mut Header,
    cap: usize,
    at: usize,
    b: &[u8],
    Tracked(perm): Tracked<&mut BlockPerm>,
)
    requires
        forall|i: int| #[trigger] old(perm).slots.contains_key(i) <==> 0 <= i < cap,
        cap >= BODY_FIRST,
        old(perm).holds_body(h, body_room_spec(cap as int)),
        at == old(perm).text().len(),
        at + b@.len() <= body_room_spec(cap as int),
    ensures
        final(perm).text() == old(perm).text() + b@,
        final(perm).rc == old(perm).rc,
        final(perm).meta == old(perm).meta,
        final(perm).prefix == old(perm).prefix,
        final(perm).slots.dom() == old(perm).slots.dom(),
        final(perm).slots[BODY_LENGTH_WORD as int] == old(perm).slots[BODY_LENGTH_WORD as int],
        forall|i: int|
            0 <= i < cap ==> (#[trigger] final(perm).slots[i]).ptr() == old(perm).slots[i].ptr(),
{
    debug_assert!(at + b.len() <= body_room(cap));
    // 生のポインタだけで写す。`copy_nonoverlapping` は、b が写す先と重ならないことを前提にする。このヒープの文字列から
    // 写すとき (`string_concat` の右辺、`String.show` の写す元、作り直しの left) は、写す先がいつも別のブロック
    // である。呼ぶ側の `&str` は、`string_push` の Safety が left 自身の中身を指さないことを求める
    // (docs/spec/object-model.md の「バイト列と文字列」)
    unsafe {
        std::ptr::copy_nonoverlapping(
            b.as_ptr(),
            slot_ptr(h, BODY_FIRST).cast::<u8>().add(at),
            b.len(),
        );
    }
}

/// `h` のペイロードの `i` バイト目を `b` に書き換える。`i` は今の ghost のバイト列の中の位置で、長さは変わらない。
/// 長さの語と、ほかの欄は書かない。
#[verifier::external_body]
#[inline]
pub(crate) fn write_byte(
    h: *mut Header,
    cap: usize,
    i: usize,
    b: u8,
    Tracked(perm): Tracked<&mut BlockPerm>,
)
    requires
        forall|k: int| #[trigger] old(perm).slots.contains_key(k) <==> 0 <= k < cap,
        cap >= BODY_FIRST,
        old(perm).holds_body(h, body_room_spec(cap as int)),
        old(perm).text().len() <= body_room_spec(cap as int),
        i < old(perm).text().len(),
    ensures
        final(perm).text() == old(perm).text().update(i as int, b),
        final(perm).rc == old(perm).rc,
        final(perm).meta == old(perm).meta,
        final(perm).prefix == old(perm).prefix,
        final(perm).slots.dom() == old(perm).slots.dom(),
        final(perm).slots[BODY_LENGTH_WORD as int] == old(perm).slots[BODY_LENGTH_WORD as int],
        forall|k: int|
            0 <= k < cap ==> (#[trigger] final(perm).slots[k]).ptr() == old(perm).slots[k].ptr(),
{
    debug_assert!(i < body_room(cap));
    unsafe {
        slot_ptr(h, BODY_FIRST).cast::<u8>().add(i).write(b);
    }
}

/// `h` の中身を `&[u8]` として借りる。借りている間、権限 (と同じブロック) は書き換えられない。
#[verifier::external_body]
#[inline]
pub(crate) fn bytes(h: *mut Header, len: usize, Tracked(perm): Tracked<&BlockPerm>) -> (r: &[u8])
    requires
        perm.holds_body(h, len as int),
        len == perm.text().len(),
    ensures
        r@ == perm.text(),
{
    unsafe { std::slice::from_raw_parts(slot_ptr(h, BODY_FIRST).cast::<u8>().cast_const(), len) }
}

/// `h` の中身の位置。指す先を読めるのは、物体が生きていて、書き換えていない間だけである。
#[verifier::external_body]
#[inline]
pub(crate) fn bytes_ptr(
    h: *mut Header,
    len: usize,
    Tracked(perm): Tracked<&BlockPerm>,
) -> *const [u8]
    requires
        perm.holds_body(h, len as int),
        len == perm.text().len(),
{
    std::ptr::slice_from_raw_parts(slot_ptr(h, BODY_FIRST).cast::<u8>().cast_const(), len)
}

/// `h` のペイロードの `at` バイト目 (今の長さの位置) の番地。そこから容量の終わりまでを外から書かせる。何も書かず、
/// 権限も変えない。
#[verifier::external_body]
#[inline]
pub(crate) fn bytes_lend(
    h: *mut Header,
    cap: usize,
    at: usize,
    Tracked(perm): Tracked<&BlockPerm>,
) -> *mut u8
    requires
        cap >= BODY_FIRST,
        perm.holds_body(h, body_room_spec(cap as int)),
        at == perm.text().len(),
        at <= body_room_spec(cap as int),
{
    debug_assert!(at <= body_room(cap));
    unsafe { slot_ptr(h, BODY_FIRST).cast::<u8>().add(at) }
}

/// `bytes_lend` の位置から外が書いた `n` バイトを、ghost のバイト列に足す。中身はメモリにあるバイトそのもので、
/// Verus はその値を知らないので長さだけを約束する。メモリも長さの語も書かない。
///
/// # Safety
/// `bytes_lend` の位置から `n` バイトを、外の書き手がすでに書き終えている。ページの記憶は確保で 0 にしないので、
/// 書かれていないバイトを足すと、後の `bytes` が初期化していない記憶を読む。この前提を確かめられるのは貸した側だけ
/// なので、呼ぶのは `Heap::bytes_commit` の中の `commit_in_place` だけである (docs/spec/object-model.md の「`unsafe` の核」の T10)。
#[verifier::external_body]
#[inline]
pub(crate) unsafe fn bytes_commit(
    h: *mut Header,
    cap: usize,
    at: usize,
    n: usize,
    Tracked(perm): Tracked<&mut BlockPerm>,
)
    requires
        forall|i: int| #[trigger] old(perm).slots.contains_key(i) <==> 0 <= i < cap,
        cap >= BODY_FIRST,
        old(perm).holds_body(h, body_room_spec(cap as int)),
        at == old(perm).text().len(),
        at + n <= body_room_spec(cap as int),
    ensures
        final(perm).text().len() == at + n,
        final(perm).text().subrange(0, at as int) == old(perm).text(),
        final(perm).rc == old(perm).rc,
        final(perm).meta == old(perm).meta,
        final(perm).prefix == old(perm).prefix,
        final(perm).slots == old(perm).slots,
{
    // 書くのは外で、ここは ghost のバイト列を伸ばすだけなので、位置は使わない
    let _ = h;
    debug_assert!(at + n <= body_room(cap));
}

/// `h` のペイロードの `at` バイト目から `s` のバイト列を写す。約束は `write_bytes` と同じである。
#[inline]
pub(crate) fn write_text(
    h: *mut Header,
    cap: usize,
    at: usize,
    s: &str,
    Tracked(perm): Tracked<&mut BlockPerm>,
)
    requires
        forall|i: int| #[trigger] old(perm).slots.contains_key(i) <==> 0 <= i < cap,
        cap >= BODY_FIRST,
        old(perm).holds_body(h, body_room_spec(cap as int)),
        at == old(perm).text().len(),
        at + s.spec_bytes().len() <= body_room_spec(cap as int),
    ensures
        final(perm).text() == old(perm).text() + s.spec_bytes(),
        final(perm).rc == old(perm).rc,
        final(perm).meta == old(perm).meta,
        final(perm).prefix == old(perm).prefix,
        final(perm).slots.dom() == old(perm).slots.dom(),
        final(perm).slots[BODY_LENGTH_WORD as int] == old(perm).slots[BODY_LENGTH_WORD as int],
        forall|i: int|
            0 <= i < cap ==> (#[trigger] final(perm).slots[i]).ptr() == old(perm).slots[i].ptr(),
{
    write_bytes(h, cap, at, s.as_bytes(), Tracked(perm));
}

/// `h` の中身を `str` として借りる。借りている間、権限 (と同じブロック) は書き換えられない。
#[inline]
pub(crate) fn text(h: *mut Header, len: usize, Tracked(perm): Tracked<&BlockPerm>) -> (r: &str)
    requires
        perm.holds_body(h, len as int),
        len == perm.text().len(),
        valid_utf8(perm.text()),
    ensures
        r.spec_bytes() == perm.text(),
{
    let b = bytes(h, len, Tracked(perm));
    let r = unsafe { str::from_utf8_unchecked(b) };
    proof {
        assert(r.spec_bytes() =~= perm.text());
    }
    r
}

/// `h` の中身の位置。公開の `string` が返す。指す先を読めるのは、物体が生きていて、`string_push` か `string_concat` で
/// 書き換えていない間だけである (docs/spec/object-model.md の「バイト列と文字列」)。
#[inline]
pub(crate) fn text_ptr(h: *mut Header, len: usize, Tracked(perm): Tracked<&BlockPerm>) -> *const str
    requires
        perm.holds_body(h, len as int),
        len == perm.text().len(),
        valid_utf8(perm.text()),
{
    bytes_ptr(h, len, Tracked(perm)) as *const str
}

} // verus!
