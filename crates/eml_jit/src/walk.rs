//! debugビルドのJITのホストが、finalizeした`App`を読み戻し、`image::emit`が書いたと言う値と欄ごとに比べる。どの行も
//! その型の欄をすべて並べた分解の形で読むので、書く側の位置の誤りは違う値として見つかる。`Str`と`Slice`は、指す範囲が
//! `emit`の定義した物の中にあり揃っていることを確かめてから読み、塊の中身 (名前、文字列、Cの引数の類の番号) も、
//! 塊に置く前の元のバイトと比べる (docs/spec/native.mdの「`Image`」)。
#![allow(unsafe_code)]

use std::collections::HashMap;

use eml_cabi::CCall;
use eml_runtime::image::{
    App, CRow, CodeRow, DatumRow, DoorRow, Doors, FnRow, Image, MaskRow, PapRow, SiteRow, Slice,
    Str,
};

use eml_native::{Readback, Value};

type Key = (&'static str, usize, &'static str);

/// 読んだ欄を、書いた欄と比べる。
struct Walk {
    expected: HashMap<Key, u64>,
    texts: HashMap<Key, Vec<u8>>,
    /// `emit`が定義した物の番地の範囲`[start, start + len)`。
    objects: Vec<(usize, usize)>,
}

impl Walk {
    fn check(&mut self, ty: &'static str, row: usize, field: &'static str, actual: u64) {
        let expected = self.expected.remove(&(ty, row, field)).unwrap_or_else(|| {
            panic!("the image has `{ty}[{row}].{field}`, which was not written")
        });
        assert_eq!(
            actual, expected,
            "`{ty}[{row}].{field}` is not what the image was written with"
        );
    }

    /// `[ptr, ptr + bytes)`が`emit`の定義した物1つの中にあるか。空の範囲はどこも指さなくてよい。
    fn within(&self, (ty, row, field): Key, ptr: usize, bytes: usize) {
        if bytes == 0 {
            return;
        }
        assert!(
            self.objects
                .iter()
                .any(|&(start, len)| start <= ptr && ptr + bytes <= start + len),
            "`{ty}[{row}].{field}` spans {bytes} bytes outside the objects the image defined"
        );
    }

    /// 指す範囲のバイトを、`emit`が塊に置いた中身と比べる。
    fn bytes(&mut self, key: Key, actual: &[u8]) {
        let (ty, row, field) = key;
        let expected = self.texts.remove(&key).unwrap_or_default();
        assert_eq!(
            actual,
            &expected[..],
            "the bytes `{ty}[{row}].{field}` points to are not what the image was written with"
        );
    }

    /// `Str`の欄を比べる。
    ///
    /// # Safety
    /// `objects`の範囲は、どれも読める物である。
    unsafe fn str(&mut self, ty: &'static str, row: usize, [ptr, len]: [&'static str; 2], s: Str) {
        let Str { ptr: p, len: n } = s;
        self.check(ty, row, ptr, p.addr() as u64);
        self.check(ty, row, len, n as u64);
        self.within((ty, row, ptr), p.addr(), n);
        // SAFETY: 範囲は`emit`の定義した読める物の中にあり、空ならnullでも読まない
        let actual = unsafe { Slice::<u8> { ptr: p, len: n }.as_slice() };
        self.bytes((ty, row, ptr), actual);
    }

    /// 書いた値と比べず、同じかだけを確かめる。後で`check`が比べる欄を、型の値にする前に語のまま確かめる。
    fn peek(&self, (ty, row, field): Key, actual: u64) {
        assert_eq!(
            Some(&actual),
            self.expected.get(&(ty, row, field)),
            "`{ty}[{row}].{field}` is not what the image was written with"
        );
    }

    /// `Slice`の欄を比べ、その行を返す。
    ///
    /// # Safety
    /// `objects`の範囲は、どれも読める物で、`T`はどのバイトの並びも正しい値である型 (整数、生のポインタ、nullの
    /// ありうる関数のポインタだけを持つ型) である。そうでない型は`rows`で読む。
    unsafe fn slice<'a, T>(
        &mut self,
        ty: &'static str,
        row: usize,
        names: [&'static str; 2],
        slice: Slice<T>,
    ) -> &'a [T] {
        let (p, n) = self.rows(ty, row, names, slice);
        // SAFETY: 範囲は`emit`の定義した読み取り専用の物の中にあって`T`に揃い、moduleが生きている間ある。`T`はどの
        // バイトの並びも正しい値である (呼ぶ側の約束)
        unsafe { Slice { ptr: p, len: n }.as_slice() }
    }

    /// `Slice`の欄を比べ、行の先頭の番地と行の数を返す。範囲が定義した物の中にあり、`T`に揃うことを確かめる。
    fn rows<T>(
        &mut self,
        ty: &'static str,
        row: usize,
        [ptr, len]: [&'static str; 2],
        slice: Slice<T>,
    ) -> (*const T, usize) {
        let Slice { ptr: p, len: n } = slice;
        self.check(ty, row, ptr, p.addr() as u64);
        self.check(ty, row, len, n as u64);
        // 行の型はどれも空でないので、行の数は定義した物のバイト数を超えない。超えなければ、バイト数を番地の差で取っても
        // 回り込まない。型の大きさを名指す式はABIの文の走査が読むので、総称の型では書かない
        let largest = self.objects.iter().map(|&(_, len)| len).max().unwrap_or(0);
        assert!(
            n <= largest,
            "`{ty}[{row}].{ptr}` has {n} rows, more than any object the image defined"
        );
        let end = p.wrapping_add(n).addr();
        self.within((ty, row, ptr), p.addr(), end.wrapping_sub(p.addr()));
        assert!(
            n == 0 || p.is_aligned(),
            "`{ty}[{row}].{ptr}` is not aligned for its rows"
        );
        (p, n)
    }
}

/// `app`を読み、`readback`の欄をすべて比べる。`address`は書いた値の番地である。違えばpanicする。どの行も、揃っている
/// ことと範囲を確かめてから読む。nullにならない関数のポインタ (`CCall.bridge`) は、語のまま比べてから型の値にする。
///
/// # Safety
/// `app`は、`emit`が`readback`とともに書いて定義し、finalizeしたmoduleの根を指し、moduleは呼び出しの間生きている。
pub(crate) unsafe fn walk(app: *const App, readback: &Readback, address: impl Fn(Value) -> u64) {
    let mut walk = Walk {
        expected: readback
            .fields
            .iter()
            .map(|w| ((w.ty, w.row, w.field), address(w.value)))
            .collect(),
        texts: readback
            .texts
            .iter()
            .map(|t| ((t.ty, t.row, t.field), t.bytes.clone()))
            .collect(),
        objects: readback
            .objects
            .iter()
            .map(|&(object, len, _)| (address(object) as usize, len))
            .collect(),
    };
    assert!(app.is_aligned(), "the root is not aligned for `App`");
    // SAFETY: 根は揃っていて、読める。`App`の欄はどれも、どのバイトの並びも正しい値である (nullのありうる関数の
    // ポインタは`Option`に入れてある)
    let App { abi, image, doors } = unsafe { app.read() };
    walk.check("App", 0, "abi", abi.addr() as u64);
    let Image {
        functions,
        files,
        data,
        paps,
        entries,
        c,
        panic_effect,
        io_effect,
    } = image;
    walk.check("Image", 0, "panic_effect", panic_effect.into());
    walk.check("Image", 0, "io_effect", io_effect.into());
    let image = ("Image", 0);
    // SAFETY: どの`Slice`も、比べてから行を読む (`Walk::slice`)
    unsafe {
        let functions = walk.slice(
            image.0,
            image.1,
            ["functions.ptr", "functions.len"],
            functions,
        );
        let mut next_site = 0;
        for (i, row) in functions.iter().enumerate() {
            let FnRow {
                name,
                code,
                size,
                sites,
                value,
            } = *row;
            walk.str("FnRow", i, ["name.ptr", "name.len"], name);
            walk.check("FnRow", i, "code", code.addr() as u64);
            walk.check("FnRow", i, "size", size.into());
            walk.check("FnRow", i, "value", value.addr() as u64);
            for site in walk.slice("FnRow", i, ["sites.ptr", "sites.len"], sites) {
                let SiteRow { file, line, column } = *site;
                walk.check("SiteRow", next_site, "file", file.into());
                walk.check("SiteRow", next_site, "line", line.into());
                walk.check("SiteRow", next_site, "column", column.into());
                next_site += 1;
            }
        }
        for (i, file) in walk
            .slice(image.0, image.1, ["files.ptr", "files.len"], files)
            .iter()
            .enumerate()
        {
            walk.str("Str", i, ["ptr", "len"], *file);
        }
        let data = walk.slice(image.0, image.1, ["data.ptr", "data.len"], data);
        let mut next_item = 0;
        for (i, row) in data.iter().enumerate() {
            let DatumRow {
                kind,
                bits,
                text,
                code,
                slot,
                items,
            } = *row;
            walk.check("DatumRow", i, "kind", kind.into());
            walk.check("DatumRow", i, "bits", bits);
            walk.str("DatumRow", i, ["text.ptr", "text.len"], text);
            walk.check("DatumRow", i, "code", code.addr() as u64);
            walk.check("DatumRow", i, "slot", slot.addr() as u64);
            for item in walk.slice("DatumRow", i, ["items.ptr", "items.len"], items) {
                let MaskRow { effect, keep, skip } = *item;
                walk.check("MaskRow", next_item, "effect", effect.into());
                walk.check("MaskRow", next_item, "keep", keep.into());
                walk.check("MaskRow", next_item, "skip", skip.into());
                next_item += 1;
            }
        }
        for (i, row) in walk
            .slice(image.0, image.1, ["paps.ptr", "paps.len"], paps)
            .iter()
            .enumerate()
        {
            let PapRow { rest, code } = *row;
            walk.check("PapRow", i, "rest", rest.into());
            walk.check("PapRow", i, "code", code.addr() as u64);
        }
        for (i, row) in walk
            .slice(image.0, image.1, ["entries.ptr", "entries.len"], entries)
            .iter()
            .enumerate()
        {
            let CodeRow { code, sig } = *row;
            walk.check("CodeRow", i, "code", code.addr() as u64);
            walk.check("CodeRow", i, "sig", sig);
        }
        // `CRow`は、nullにならない`CCall.bridge`を持つので、`&[CRow]`にしない。行ごとに、その欄を語として読んで
        // 書いた値と比べてから、行を型の値として読む
        let (rows, n) = walk.rows(image.0, image.1, ["c.ptr", "c.len"], c);
        for i in 0..n {
            let row = rows.add(i);
            let bridge = (&raw const (*row).call.bridge).cast::<usize>().read();
            walk.peek(("CRow", i, "call.bridge"), bridge as u64);
            let CRow {
                name,
                params,
                ret,
                call,
                dtor,
            } = row.read();
            walk.str("CRow", i, ["name.ptr", "name.len"], name);
            let params = walk.slice("CRow", i, ["params.ptr", "params.len"], params);
            walk.bytes(("CRow", i, "params.ptr"), params);
            walk.check("CRow", i, "ret", ret.into());
            let CCall { bridge, callee } = call;
            walk.check("CRow", i, "call.bridge", bridge as usize as u64);
            walk.check("CRow", i, "call.callee", callee.addr() as u64);
            walk.check(
                "CRow",
                i,
                "dtor",
                dtor.map_or(0, |dtor| dtor as usize as u64),
            );
        }
    }
    let Doors {
        main,
        root_result,
        start,
        resume,
        resume_io,
        job,
        result_rc,
        argv,
    } = doors;
    for (i, row) in [main, root_result, start, resume, resume_io, job]
        .into_iter()
        .enumerate()
    {
        let DoorRow {
            thunk,
            code,
            params,
        } = row;
        walk.check(
            "DoorRow",
            i,
            "thunk",
            thunk.map_or(0, |thunk| thunk as usize as u64),
        );
        walk.check("DoorRow", i, "code", code.addr() as u64);
        walk.check("DoorRow", i, "params", params.into());
    }
    walk.check("Doors", 0, "result_rc", result_rc.into());
    walk.check("Doors", 0, "argv", argv.into());
    let left: Vec<_> = walk.expected.keys().collect();
    assert!(left.is_empty(), "the image lacks written fields {left:?}");
    let left: Vec<_> = walk.texts.keys().collect();
    assert!(left.is_empty(), "the image lacks written bytes {left:?}");
}
