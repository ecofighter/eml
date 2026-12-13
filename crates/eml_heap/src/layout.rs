//! `eml_heap`自身が読む物体の語の位置、つまりヘッダの形、`Kind::Data`の数の語、箱の値の語、`String`と`Bytes`と`Raw`の
//! 中身の長さか数の語と最初の語を定める唯一の所
//! (docs/spec/object-model.md の「語の位置」)。`eml_heap`の復号、アロケータ、ポインタの関数、ヒープの述語はここを通り、
//! コード生成器はすべての値をここから取る。実行の関数はどれもspecの対を持ち、`ensures`がそのspecなので、コード生成器の
//! 使う値がヒープ自身の頼る規則と同じであることをVerusが証明する。
//!
//! `scan`の印`Meta::EXTENDED_SCAN`は、設計として`INLINE_SCAN_LIMIT`と同じ数である。上限より小さい`scan`のバイトは走査する
//! 語の数そのものなので、収まらない最小の数が印になる。復号 (`scan_extended`、`scan_first`) が意味を持つのは`Kind::Data`
//! だけである。配列かどうかを表す述語はない。タグが0で走査する語が`INLINE_SCAN_LIMIT`個以上の`Data`は、配列と同じ`meta`を
//! 持つためである。
use vstd::prelude::*;

use crate::meta::{Kind, Meta};

verus! {

/// 1語のバイト数。
pub const WORD_BYTES: usize = 8;

/// ヘッダの語の数。
pub const HEADER_WORDS: usize = 1;

/// ヘッダの中の`rc`のバイトのずれ。
pub const RC_BYTE: usize = 0;

/// ヘッダの中の`meta`のバイトのずれ。
pub const META_BYTE: usize = 4;

/// 数の語があるとき、走査する語の数を持つペイロードの語。
pub const COUNT_WORD: usize = 0;

/// 数の語があるとき (配列では常に) の、走査する最初の語。数の語のすぐ後の語である。
pub const EXTENDED_FIRST: usize = COUNT_WORD + 1;

/// 配列でない`Data`が数の語を持つ、走査する語の最小の数。`scan`の印の値でもある。
pub const INLINE_SCAN_LIMIT: usize = 255;

/// `BigInt`と`Float`の箱の値を持つペイロードの語。
pub const BOX_VALUE_WORD: usize = 0;

/// `BigInt`と`Float`の箱のペイロードの語の数。
pub const BOX_WORDS: usize = BOX_VALUE_WORD + 1;

/// `String`と`Bytes`の、バイト列の長さを持つペイロードの語。
pub const BODY_LENGTH_WORD: usize = 0;

/// `String`と`Bytes`の、バイト列が始まるペイロードの語。長さの語のすぐ後の語である。
pub const BODY_FIRST: usize = BODY_LENGTH_WORD + 1;

/// `Raw`の、要素の数を持つペイロードの語。
pub const UNBOXED_COUNT_WORD: usize = 0;

/// `Raw`の0番目の要素のペイロードの語。数の語のすぐ後の語である。
pub const UNBOXED_FIRST: usize = UNBOXED_COUNT_WORD + 1;

/// ペイロードが`cap`語の`String`か`Bytes`に書けるバイト数。長さの語の後ろの語のすべてである。
pub open spec fn body_room_spec(cap: int) -> int {
    WORD_BYTES * (cap - BODY_FIRST)
}

/// `Raw`の`i`番目の要素のペイロードの語。
pub open spec fn unboxed_slot_spec(i: int) -> int {
    UNBOXED_FIRST + i
}

/// 要素が`n`個の`Raw`の、数の語を含めたペイロードの語の数。
pub open spec fn unboxed_words_spec(n: int) -> int {
    UNBOXED_FIRST + n
}

#[inline]
pub const fn body_room(cap: usize) -> (r: usize)
    requires
        cap >= BODY_FIRST,
        body_room_spec(cap as int) <= usize::MAX,
    ensures
        r == body_room_spec(cap as int),
{
    WORD_BYTES * (cap - BODY_FIRST)
}

#[inline]
pub const fn unboxed_slot(i: usize) -> (r: usize)
    requires
        unboxed_slot_spec(i as int) <= usize::MAX,
    ensures
        r == unboxed_slot_spec(i as int),
{
    UNBOXED_FIRST + i
}

#[inline]
pub const fn unboxed_words(n: usize) -> (r: usize)
    requires
        unboxed_words_spec(n as int) <= usize::MAX,
    ensures
        r == unboxed_words_spec(n as int),
{
    UNBOXED_FIRST + n
}

/// 物体のポインタから、ペイロードのi語目までのバイトのずれ。
pub open spec fn slot_offset_spec(i: int) -> int {
    WORD_BYTES * (HEADER_WORDS + i)
}

/// 走査する語が`scanned`個の`Data` (`array`なら配列) が数の語を持つか。
pub open spec fn data_extended_spec(scanned: nat, array: bool) -> bool {
    array || scanned >= INLINE_SCAN_LIMIT
}

/// その形に書く`scan`のバイト。
pub open spec fn data_scan_spec(scanned: nat, array: bool) -> u8 {
    if data_extended_spec(scanned, array) {
        INLINE_SCAN_LIMIT as u8
    } else {
        scanned as u8
    }
}

/// 論理的な0番目の走査する語の、ペイロードの中の位置。
pub open spec fn data_first_spec(scanned: nat, array: bool) -> int {
    if data_extended_spec(scanned, array) {
        EXTENDED_FIRST as int
    } else {
        0
    }
}

/// `scan`のバイトから、`Data`が数の語を持つかを読む。
pub open spec fn scan_extended_spec(scan: u8) -> bool {
    scan as int == INLINE_SCAN_LIMIT
}

/// `scan`のバイトから、`Data`の走査する最初の語の位置を読む。
pub open spec fn scan_first_spec(scan: u8) -> int {
    if scan_extended_spec(scan) {
        EXTENDED_FIRST as int
    } else {
        0
    }
}

/// `scan`のバイトを復号すると、符号化で選んだものに戻る。
pub proof fn lemma_data_scan(scanned: nat, array: bool)
    ensures
        scan_extended_spec(data_scan_spec(scanned, array)) == data_extended_spec(scanned, array),
        scan_first_spec(data_scan_spec(scanned, array)) == data_first_spec(scanned, array),
        !data_extended_spec(scanned, array) ==> data_scan_spec(scanned, array) as nat == scanned,
{
}

#[inline]
pub const fn data_extended(scanned: usize, array: bool) -> (r: bool)
    ensures
        r == data_extended_spec(scanned as nat, array),
{
    array || scanned >= INLINE_SCAN_LIMIT
}

#[inline]
pub const fn data_scan(scanned: usize, array: bool) -> (r: u8)
    ensures
        r == data_scan_spec(scanned as nat, array),
{
    if data_extended(scanned, array) {
        Meta::EXTENDED_SCAN
    } else {
        scanned as u8
    }
}

#[inline]
pub const fn data_first(scanned: usize, array: bool) -> (r: usize)
    ensures
        r == data_first_spec(scanned as nat, array),
{
    if data_extended(scanned, array) {
        EXTENDED_FIRST
    } else {
        0
    }
}

/// 0番目の生の語の、ペイロードの中の位置。
#[inline]
pub const fn data_raw_first(scanned: usize, array: bool) -> (r: usize)
    requires
        scanned < usize::MAX,
    ensures
        r == data_first_spec(scanned as nat, array) + scanned,
{
    data_first(scanned, array) + scanned
}

/// 数の語を含めた、その形のペイロードの語の数。
pub open spec fn data_words_spec(scanned: nat, raw: nat, array: bool) -> int {
    data_first_spec(scanned, array) + scanned + raw
}

/// `data_words_spec`の語の数。桁があふれたら`None`を返す。
#[inline]
pub const fn data_words(scanned: usize, raw: usize, array: bool) -> (r: Option<usize>)
    ensures
        r matches Some(n) ==> n == data_words_spec(scanned as nat, raw as nat, array),
        r is None ==> data_words_spec(scanned as nat, raw as nat, array) > usize::MAX,
{
    match data_first(scanned, array).checked_add(scanned) {
        Some(n) => n.checked_add(raw),
        None => None,
    }
}

/// 数の語を持たない`Data`の`meta`。前提は実行時に確かめないので、Verusの外から呼ぶ側が自分で守る。
#[inline]
pub const fn data_meta(tag: u16, scanned: usize, lin: bool) -> (r: Meta)
    requires
        !data_extended_spec(scanned as nat, false),
    ensures
        r.tag_spec() == tag,
        r.scan_spec() == data_scan_spec(scanned as nat, false),
        r.scan_spec() == scanned,
        r.kind_spec() == Kind::Data,
        r.lin_spec() == lin,
{
    Meta::new(tag, data_scan(scanned, false), Kind::Data, lin)
}

#[inline]
pub const fn scan_extended(scan: u8) -> (r: bool)
    ensures
        r == scan_extended_spec(scan),
{
    scan == Meta::EXTENDED_SCAN
}

#[inline]
pub const fn scan_first(scan: u8) -> (r: usize)
    ensures
        r == scan_first_spec(scan),
{
    if scan_extended(scan) {
        EXTENDED_FIRST
    } else {
        0
    }
}

#[inline]
pub const fn slot_byte_offset(i: usize) -> (r: usize)
    requires
        slot_offset_spec(i as int) <= usize::MAX,
    ensures
        r == slot_offset_spec(i as int),
{
    WORD_BYTES * (HEADER_WORDS + i)
}

} // verus!

// `Meta::EXTENDED_SCAN`は上限を`as u8`で作るので、上限が`u8`に収まらなくなったときの切り捨てをここで止める。
const _: () = assert!(Meta::EXTENDED_SCAN as usize == INLINE_SCAN_LIMIT);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_and_word_values_are_pinned() {
        assert_eq!(INLINE_SCAN_LIMIT, 255);
        assert_eq!((WORD_BYTES, HEADER_WORDS, RC_BYTE, META_BYTE), (8, 1, 0, 4));
        assert_eq!((COUNT_WORD, EXTENDED_FIRST), (0, 1));
        assert_eq!(slot_byte_offset(0), 8);
        assert_eq!(slot_byte_offset(1), 16);
    }

    #[test]
    fn the_box_value_word_is_pinned() {
        assert_eq!((BOX_VALUE_WORD, BOX_WORDS), (0, 1));
    }

    #[test]
    fn the_body_positions_are_pinned() {
        assert_eq!((BODY_LENGTH_WORD, BODY_FIRST), (0, 1));
        assert_eq!((UNBOXED_COUNT_WORD, UNBOXED_FIRST), (0, 1));
        let large = 1 << 40;
        assert_eq!(
            [body_room(1), body_room(2), body_room(large)],
            [0, 8, 8 * (large - 1)]
        );
        assert_eq!(
            [unboxed_slot(0), unboxed_slot(1), unboxed_slot(large)],
            [1, 2, large + 1]
        );
        assert_eq!(
            [unboxed_words(0), unboxed_words(1), unboxed_words(large)],
            [1, 2, large + 1]
        );
    }

    /// 長さの語の分を容量から数で引く綴り。この見張り自身が`eml_heap`の中でこの綴りを書かないように、分けて書く。
    const CAP_LESS_ONE: &str = concat!("cap", " - 1");

    /// 位置を数で綴る所を数える。`(呼び出し, slots[数], CAP_LESS_ONE)`の数である。呼び出しは、位置を取る関数の2つ目の引数が
    /// 整数の字面であるものを数える。
    fn body_position_spellings(text: &str) -> (usize, usize, usize) {
        const CALLS: &[&str] = &[
            "slot_ptr", "slot_get", "slot_put", "p_word", "p_init", "word_at",
        ];
        let s = crate::trust::prepare(text);
        // 外の括弧と`as 型`を剥いだ後に整数の字面なら数える。`0 as int`も`(1)`も同じ位置の綴りである
        let is_literal = |arg: &[char]| {
            let arg: String = arg.iter().collect();
            let mut arg = arg.trim();
            loop {
                if let Some(inner) = arg.strip_prefix('(').and_then(|a| a.strip_suffix(')')) {
                    arg = inner.trim();
                    continue;
                }
                let cast = arg.rsplit_once(" as ").filter(|(_, ty)| {
                    let ty = ty.trim();
                    !ty.is_empty() && ty.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                });
                match cast {
                    Some((value, _)) => arg = value.trim(),
                    None => break,
                }
            }
            arg.starts_with(|c: char| c.is_ascii_digit())
                && arg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        let mut found = (0, 0, 0);
        for i in 0..s.len() {
            for name in CALLS {
                let open = i + name.len();
                if !(crate::trust::word_at(&s, i, name) && s.get(open) == Some(&'(')) {
                    continue;
                }
                // 入れ子の括弧の中のカンマは区切りでない
                let mut args = vec![open + 1];
                let mut depth = 0usize;
                let mut j = open + 1;
                while j < s.len() {
                    match s[j] {
                        '(' | '[' | '{' => depth += 1,
                        ')' | ']' | '}' if depth == 0 => break,
                        ')' | ']' | '}' => depth -= 1,
                        ',' if depth == 0 => args.push(j + 1),
                        _ => {}
                    }
                    j += 1;
                }
                args.push(j + 1);
                if args.len() >= 3 && is_literal(&s[args[1]..args[2] - 1]) {
                    found.0 += 1;
                }
            }
            if crate::trust::word_at(&s, i, "slots") && s.get(i + 5) == Some(&'[') {
                let close = (i + 6..s.len()).find(|&j| s[j] == ']').unwrap_or(s.len());
                if is_literal(&s[i + 6..close]) {
                    found.1 += 1;
                }
            }
            let after = i + CAP_LESS_ONE.len();
            if crate::trust::word_at(&s, i, CAP_LESS_ONE)
                && !s
                    .get(after)
                    .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
            {
                found.2 += 1;
            }
        }
        found
    }

    /// `eml_heap`の中で物体の位置を数で綴るのは、ここと、中身の形を持たない物体の所だけである
    /// (docs/spec/object-model.mdの「語の位置」)。この検査は綴りを見つけるだけで、位置が正しいことは
    /// `heap::tests::bodies`が確かめる。
    #[test]
    fn only_layout_spells_body_positions() {
        for (file, text) in crate::trust::FILES {
            let allowed = match *file {
                "layout.rs" => continue,
                // 空きのリストの次のブロックへの繋ぎで、物体の位置でない
                "alloc.rs" => (2, 9, 0),
                // `Foreign`の物体の値と破棄の関数の語
                "foreign.rs" => (9, 0, 0),
                // `lemma_last_ready`の`Data`の走査する語
                "heap/ctx/proof.rs" => (1, 0, 0),
                _ => (0, 0, 0),
            };
            assert_eq!(
                body_position_spellings(text),
                allowed,
                "{file} spells an object position with a number"
            );
        }
    }

    #[test]
    fn body_position_spellings_are_found() {
        let text = "\
            slot_ptr(h, 1)\n\
            self.core.slot_get(h, 0)\n\
            slot_put(h, 2, v)\n\
            p_word(self.core.perm(x), 0)\n\
            p_init(p, 0usize)\n\
            h.word_at(f(a, b), 1)\n\
            slot_ptr(h, BODY_FIRST)\n\
            p_word(p, 1 + i)\n\
            word_at(s, i, \"255\")\n\
            xslot_ptr(h, 0)\n\
            // slot_ptr(h, 0)\n\
            p.slots[0] == q.slots[ 1 ]\n\
            p.slots[i] old_slots[0]\n\
            p_word(p, 0 as int) slot_get(h, (1)) p_init(p, (0 as int))\n\
            p_word(p, (0) as nat) p_word(p, BODY_FIRST as int) p_word(p, (i))\n\
            p.slots[0 as int] p.slots[(1)] p.slots[i as int]\n\
            8 * (CAP1) <= CAP10 + CAP1x\n"
            .replace("CAP1", CAP_LESS_ONE);
        assert_eq!(body_position_spellings(&text), (10, 4, 1));
    }

    #[test]
    fn data_shapes_have_a_count_word_from_255_scanned_words_or_as_arrays() {
        // (scanned, array) から (extended, scan, first, raw first) へ
        let cases = [
            ((0, false), (false, 0, 0, 0)),
            ((254, false), (false, 254, 0, 254)),
            ((255, false), (true, 255, 1, 256)),
            ((300, false), (true, 255, 1, 301)),
            ((0, true), (true, 255, 1, 1)),
            ((254, true), (true, 255, 1, 255)),
            ((255, true), (true, 255, 1, 256)),
            ((300, true), (true, 255, 1, 301)),
        ];
        for ((scanned, array), expected) in cases {
            let got = (
                data_extended(scanned, array),
                data_scan(scanned, array),
                data_first(scanned, array),
                data_raw_first(scanned, array),
            );
            assert_eq!(got, expected, "scanned = {scanned}, array = {array}");
            let scan = data_scan(scanned, array);
            assert_eq!(
                (scan_extended(scan), scan_first(scan)),
                (expected.0, expected.2)
            );
        }
        assert_eq!(data_words(254, 2, false), Some(256));
        assert_eq!(data_words(255, 2, false), Some(258));
        assert_eq!(data_words(0, 0, true), Some(1));
        assert_eq!(data_words(usize::MAX, 0, true), None);
        let meta = data_meta(7, 254, true);
        assert_eq!(
            (meta.tag(), meta.scan(), meta.kind(), meta.lin()),
            (7, 254, Kind::Data, true)
        );
    }

    /// `scan`の255の規則の綴り。`255` (`255u8`なども) と`EXTENDED_SCAN`を数える。
    fn count_word_spellings(text: &str) -> usize {
        let s = crate::trust::prepare(text);
        (0..s.len())
            .filter(|&i| {
                (crate::trust::word_at(&s, i, "255")
                    && !s.get(i + 3).is_some_and(|c| c.is_ascii_digit()))
                    || crate::trust::word_at(&s, i, "EXTENDED_SCAN")
            })
            .count()
    }

    #[test]
    fn only_layout_spells_the_count_word_rule() {
        for (file, text) in crate::trust::FILES {
            let allowed = match *file {
                "layout.rs" | "externs.rs" => continue,
                "meta.rs" => 1,
                _ => 0,
            };
            assert_eq!(
                count_word_spellings(text),
                allowed,
                "{file} spells the count word rule"
            );
        }
    }

    #[test]
    fn count_word_spellings_are_found() {
        let text = "a == 255\nb != 255u8\nMeta::EXTENDED_SCAN\n// 255\nc == 2550\nx0255\n";
        assert_eq!(count_word_spellings(text), 3);
    }
}
