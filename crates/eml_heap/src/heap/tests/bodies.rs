//! 中身の位置の定数 (docs/spec/object-model.mdの「語の位置」)。公開の操作で作った`String`、`Bytes`、`Raw`、配列を、
//! `layout`の定数の位置から生のポインタで読み、長さと中身がヒープの持つものに等しいことを確かめる。コード生成器は
//! これらの定数の位置を直に読むので、定数とヒープが食い違えばここが落ちる。

use super::ctx::ctx;
use super::mortal;
use crate::layout::{
    BODY_FIRST, BODY_LENGTH_WORD, COUNT_WORD, EXTENDED_FIRST, UNBOXED_COUNT_WORD, UNBOXED_FIRST,
};
use crate::meta::slot_ptr;
use crate::{Ctx, Heap, Mode, Word};

const LENGTHS: [usize; 3] = [0, 1, 1000];

/// ペイロードの`i`語目の値。
unsafe fn word(w: Word, i: usize) -> usize {
    unsafe { slot_ptr(w.as_ptr(), i).read() }.bits()
}

/// `BODY_FIRST`の語から始まる`n`バイト。
unsafe fn body_bytes(w: Word, n: usize) -> Vec<u8> {
    let p = slot_ptr(w.as_ptr(), BODY_FIRST).cast::<u8>();
    unsafe { std::slice::from_raw_parts(p, n) }.to_vec()
}

fn release<M: Mode>(ctx: &mut Ctx<M>, w: Word) {
    unsafe { ctx.heap_mut().decref(w) }.unwrap();
}

fn strings_keep_their_length_and_bytes_at_the_body_positions<M: Mode>() {
    let mut heap = Heap::<M>::new();
    for n in LENGTHS {
        let s: String = (0..n).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
        let w = heap.alloc_string(&s);
        unsafe {
            assert_eq!(word(w, BODY_LENGTH_WORD), n, "n = {n}");
            assert_eq!(body_bytes(w, n), s.as_bytes(), "n = {n}");
        }
        unsafe { heap.decref(w) }.unwrap();
    }
    assert_eq!(mortal(&mut heap), 0);
}

fn bytes_keep_their_length_and_bytes_at_the_body_positions<M: Mode>() {
    let mut heap = Heap::<M>::new();
    for n in LENGTHS {
        // 0x80より上のバイトも混ぜる
        let b: Vec<u8> = (0..n).map(|i| (i * 37 + 200) as u8).collect();
        let w = heap.alloc_bytes(&b);
        unsafe {
            assert_eq!(word(w, BODY_LENGTH_WORD), n, "n = {n}");
            assert_eq!(body_bytes(w, n), b, "n = {n}");
        }
        unsafe { heap.decref(w) }.unwrap();
    }
    assert_eq!(mortal(&mut heap), 0);
}

/// `Raw`の要素は生のビット列なので、`Int`の配列も`Float`の配列も同じ位置に置く。
fn unboxed_arrays_keep_their_count_and_elements_at_the_unboxed_positions<M: Mode>() {
    let mut ctx = ctx::<M>();
    let ints = |i: usize| (i as i64 * 3 - 500) as u64;
    let floats = |i: usize| (i as f64 * 0.5 - 7.25).to_bits();
    for element in [&ints as &dyn Fn(usize) -> u64, &floats] {
        for n in LENGTHS {
            let w = ctx.unboxed_make(n as i64, 0, false).unwrap();
            for i in 0..n {
                let set = unsafe { ctx.unboxed_set(w, i as i64, element(i)) }.unwrap();
                assert_eq!(set, w);
            }
            unsafe {
                assert_eq!(word(w, UNBOXED_COUNT_WORD), n, "n = {n}");
                for i in 0..n {
                    assert_eq!(
                        word(w, UNBOXED_FIRST + i) as u64,
                        element(i),
                        "n = {n}, i = {i}"
                    );
                }
            }
            release(&mut ctx, w);
        }
    }
    assert_eq!(mortal(&mut ctx), 0);
}

fn arrays_keep_their_count_and_elements_at_the_count_positions<M: Mode>() {
    let mut ctx = ctx::<M>();
    for n in LENGTHS {
        let mut a = unsafe { ctx.array_make(n as i64, Word::imm(0), false) }.unwrap();
        for i in 0..n {
            a = unsafe { ctx.array_set(a, i as i64, Word::imm(i as i64 - 3)) }.unwrap();
        }
        unsafe {
            assert_eq!(word(a, COUNT_WORD), n, "n = {n}");
            for i in 0..n {
                assert_eq!(
                    word(a, EXTENDED_FIRST + i),
                    Word::imm(i as i64 - 3).bits(),
                    "n = {n}, i = {i}"
                );
            }
        }
        release(&mut ctx, a);
    }
    assert_eq!(mortal(&mut ctx), 0);
}

both_modes!(
    strings_keep_their_length_and_bytes_at_the_body_positions,
    bytes_keep_their_length_and_bytes_at_the_body_positions,
    unboxed_arrays_keep_their_count_and_elements_at_the_unboxed_positions,
    arrays_keep_their_count_and_elements_at_the_count_positions,
);
