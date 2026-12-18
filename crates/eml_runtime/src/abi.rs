//! 実行系のABIの識別子 (docs/spec/native.mdの「ABIの識別子」)。コンパイラに組み込んだ`eml_runtime`と、アプリがリンクする
//! 実行系のライブラリの`eml_runtime`が、同じ`text()`と同じ閉包のソースを持つことを、記号`eml_abi_<ID>`の名前で確かめる。
#![allow(unsafe_code)]

use std::any::type_name;
use std::fmt::Write;
use std::mem::{align_of, offset_of, size_of};

use eml_cabi::CCall;
use eml_extern::{
    Address, CHandleId, CInt, CParam, CRet, EffectRow, Extern, ExternEffect, ExternType,
    FunctionRow, RuntimeEntry, TypeRow,
};
use eml_heap::rc::{DECREF_FAST_BIAS, DECREF_FAST_SPAN, DUP_FAST_BIAS, DUP_FAST_SPAN};
use eml_heap::{
    BEAT, CTX_CLOCK, CTX_FAULT, CTX_JMP, CTX_STACK_LIMIT, CTX_STOP, CTX_YIELD_ABORT,
    CTX_YIELD_TARGET, Kind, MaskItem, Meta, Word, layout,
};

use crate::image::{
    App, CRow, CodeRow, DatumRow, DoorRow, Doors, FnRow, Image, MaskRow, PapRow, SiteRow, Slice,
    Str,
};
use crate::mode::Fast;

/// `text()`のFNV-1a-64を、小文字の16進16桁で書いたもの。識別子の前半で、`ID`と`MARK`の記号の両方が使う。
/// `export_name`はリテラルを求めるので、値はここに書き、テスト`the_id_is_the_hash_of_the_text`が`text()`と比べる。
macro_rules! abi_id {
    () => {
        "b0b72ffe14977d41"
    };
}

/// 実行系のABIの識別子。前半は`text()`の識別子で、後半は`build.rs`が計算する実行系の閉包のソースの要約である。
pub const ID: &str = concat!(abi_id!(), "_", env!("EML_RUNTIME_SOURCE"));

/// `MARK`の記号。生成したコードは`App.abi`でこの記号を取り込む。
pub const SYMBOL: &str = concat!("eml_abi_", abi_id!(), "_", env!("EML_RUNTIME_SOURCE"));

/// ABIの印。アプリの始まりは、`App.abi`がこの番地を指すかを確かめる。中身は読まない。
// SAFETY: 記号`eml_abi_<16桁の16進>_<16桁の16進>`を定義するのはこの静的な値だけである。`eml_`で始まる記号は利用者のCの記号に
// なれず、エントリの記号は`eml_x_`か`eml_rt_`で始まるか`eml_fatal`なので、ほかの定義と重ならない
// (docs/spec/native.mdの「記号の名前」)
#[unsafe(export_name = concat!("eml_abi_", abi_id!(), "_", env!("EML_RUNTIME_SOURCE")))]
pub static MARK: u8 = 0;

/// 識別子のもとになる文。行の種類と順は決まっている (docs/spec/native.mdの「ABIの識別子」)。
pub fn text() -> String {
    let mut out = String::new();
    version(&mut out);
    heap(&mut out);
    ctx(&mut out);
    layouts(&mut out);
    constants(&mut out);
    encoders(&mut out);
    tags(&mut out);
    entries(&mut out);
    externs(&mut out);
    out
}

/// FNV-1a-64。
fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// `text()`の識別子。
pub fn id_of(text: &str) -> String {
    format!("{:016x}", fnv1a64(text.as_bytes()))
}

fn version(out: &mut String) {
    let _ = writeln!(out, "eml {}", env!("CARGO_PKG_VERSION"));
}

/// `name=value`の行を、式をそのまま名前にして書く。
macro_rules! lines {
    ($out:ident, $kind:literal; $($e:expr),* $(,)?) => {
        $( let _ = writeln!($out, concat!($kind, " {}={:?}"), stringify!($e), $e); )*
    };
}

/// `eml_native`の`mem.rs`が`eml_heap`から読む事実。標本は`data_first`の両方の`array`での値である。
fn heap(out: &mut String) {
    lines!(out, "heap";
        DECREF_FAST_BIAS, DECREF_FAST_SPAN, DUP_FAST_BIAS, DUP_FAST_SPAN,
        Word::IMM_SHIFT, Word::IMM_TAG, Word::MIN_INT, Word::MAX_INT,
        Word::UNIT.bits(), Word::EMPTY.bits(), Word::imm(1).bits(),
        Meta::TAG_MASK, Meta::SCAN_SHIFT, Meta::SCAN_MASK, Meta::KIND_SHIFT, Meta::KIND_MASK,
        layout::WORD_BYTES, layout::RC_BYTE, layout::META_BYTE, layout::BOX_VALUE_WORD,
        layout::INLINE_SCAN_LIMIT, layout::BODY_LENGTH_WORD, layout::BODY_FIRST,
        layout::UNBOXED_COUNT_WORD, layout::UNBOXED_FIRST, layout::COUNT_WORD,
        layout::EXTENDED_FIRST,
    );
    // 並びと網羅の`match`を同じ一覧から作るので、種類が増えると一覧に足すまでコンパイルできない
    macro_rules! kinds {
        ($($v:ident),*) => {{
            let _ = |kind: Kind| match kind {
                $(Kind::$v => ()),*
            };
            [$((stringify!($v), Kind::$v)),*]
        }};
    }
    for (name, kind) in kinds!(Data, BigInt, Foreign, String, Float, Bytes, Raw, Free) {
        let _ = writeln!(out, "heap Kind::{name}={}", kind as u32);
    }
    for array in [false, true] {
        for n in [0, 1, 255, 256] {
            let first = layout::data_first(n, array);
            let _ = writeln!(out, "heap layout::data_first({n}, {array})={first}");
            let _ = writeln!(
                out,
                "heap layout::slot_byte_offset(data_first({n}, {array}))={}",
                layout::slot_byte_offset(first)
            );
            let _ = writeln!(
                out,
                "heap layout::data_scan({n}, {array})={}",
                layout::data_scan(n, array)
            );
        }
    }
}

fn ctx(out: &mut String) {
    lines!(out, "ctx";
        CTX_YIELD_TARGET, CTX_YIELD_ABORT, CTX_FAULT, CTX_STOP, CTX_STACK_LIMIT, CTX_JMP,
        CTX_CLOCK, BEAT,
    );
}

/// 欄の型の大きさ、そろえ、名前。名前は欄の型が変わったこと (`Slice<A>`から`Slice<B>`、ポインタから整数) を、
/// 大きさの変わらないときにも見せる。
fn field<T, F>(_: fn(&T) -> &F) -> (usize, usize, &'static str) {
    (size_of::<F>(), align_of::<F>(), type_name::<F>())
}

/// 型ごとに、欄のずれ、大きさ、そろえ、型と、型の大きさの行を書く。欄の並びは型を漏れなく分解する形で確かめるので、
/// 欄が増えるとコンパイルの誤りになる。
macro_rules! layout {
    ($out:ident; $($ty:ident $(<$g:ty>)? { $($field:ident),* })*) => {$({
        type Row = $ty $(<$g>)?;
        let _ = |row: &Row| {
            let $ty { $($field: _),* } = row;
        };
        $(
            let (size, align, name) = field(|row: &Row| &row.$field);
            let _ = writeln!(
                $out,
                concat!("layout ", stringify!($ty), ".", stringify!($field), "={} size={} align={} type={}"),
                offset_of!(Row, $field), size, align, name
            );
        )*
        let _ = writeln!($out, concat!("layout ", stringify!($ty), "={}"), size_of::<Row>());
    })*};
}

fn layouts(out: &mut String) {
    layout! { out;
        Str { ptr, len }
        Slice<u8> { ptr, len }
        SiteRow { file, line, column }
        FnRow { name, code, size, sites, value }
        DatumRow { kind, bits, text, code, slot, items }
        MaskRow { effect, keep, skip }
        CRow { name, params, ret, call, dtor }
        PapRow { rest, code }
        CodeRow { code, sig }
        Image { functions, files, data, paps, entries, c, panic_effect, io_effect }
        DoorRow { thunk, code, params }
        Doors { main, root_result, start, resume, resume_io, job, result_rc, argv }
        App { abi, image, doors }
        CCall { bridge, callee }
    }
    let _ = writeln!(out, "layout MaskItem={}", size_of::<MaskItem>());
}

/// `image.rs`の公開の定数すべてと、生成したコードが読むほかの定数。
fn constants(out: &mut String) {
    use crate::image::*;
    lines!(out, "const";
        NO_FILE,
        DATUM_STRING, DATUM_BIG_INT, DATUM_FLOAT, DATUM_FN, DATUM_EMPTY_MUT_ARRAY, DATUM_EFFECT,
        DATUM_MASK, DATUM_SIG, DATUM_C,
        C_PARAM_INT, C_PARAM_FLOAT, C_PARAM_UNBOXED_ARRAY, C_PARAM_MUT_UNBOXED_ARRAY, C_PARAM_TEXT,
        C_PARAM_HANDLE, C_PARAM_NO_ARG,
        C_RET_VOID, C_RET_INT, C_RET_FLOAT, C_RET_HANDLE,
        CODE_OF_TAG, NO_EFFECT, ENTRY_AT,
        CAUSE_PURE, CAUSE_PANICS, CAUSE_EFFECTFUL, CAUSE_ZERO, CAUSE_OVERFLOW, CAUSE_BITS,
        RAISE_NONE, RAISE_PANIC, RAISE_IO, RAISE_BOTTOM,
    );
    // 生成したコードが`par`ごとにフレームに置く記録の大きさと、検査モードの監査の語。監査の語はアプリのコードには
    // 現れないが、`eml_native`が名指す定数は1つの規則で載せる
    use crate::PAR_RECORD_BYTES;
    use crate::worker::*;
    lines!(out, "const";
        PAR_RECORD_BYTES,
        COUNT_BOXES, COUNT_UNBOXES, COUNT_UNWOUND_FRAMES, COUNT_REUSES,
        DATA_UNPACK, DATA_SWITCH, DATA_RELEASE, DATA_STRUCT_UNBOX,
    );
    // 型に付いた定数と、`Kind`の変種。`Kind`は網羅の`match`で変種の増えたときに止める
    let _ = writeln!(out, "const DoorRow::ABSENT={:?}", DoorRow::ABSENT);
    for kind in [crate::Kind::I64, crate::Kind::F64] {
        let name = match kind {
            crate::Kind::I64 => "I64",
            crate::Kind::F64 => "F64",
        };
        let _ = writeln!(out, "const Kind::{name}={}", kind as u8);
    }
}

/// コンパイラの側が値を作り、ライブラリの側が読む関数の標本。`eml_runtime`の関数と、`eml_extern`と`eml_cabi`の
/// 関数を同じ種類にする。関数の本体の規則は定数の行に現れないので、値で書く。
fn encoders(out: &mut String) {
    use crate::Kind::{F64, I64};
    use crate::image::*;
    lines!(out, "encode";
        at_word(0, CAUSE_PURE), at_word(1, CAUSE_PANICS), at_word(u32::MAX, CAUSE_OVERFLOW),
        mask_bytes(0), mask_bytes(1), mask_bytes(3),
        sig_word(&[], I64), sig_word(&[], F64), sig_word(&[I64, F64, I64], I64),
        sig_word(&[I64; 46], F64),
        sig_word(&[[I64; 46].as_slice(), &[F64]].concat(), I64),
        sig_word(&[[I64; 47].as_slice(), &[F64]].concat(), I64),
        sig_word(&[I64; 65535], I64), sig_word(&[I64; 65535], F64), sig_word(&[I64; 65536], I64),
    );
    // 変種ごとに1行。網羅の`match`が、変種が増えたときに止める
    let params = [
        CParam::Int(CInt::I64),
        CParam::Float,
        CParam::UnboxedArray,
        CParam::MutUnboxedArray,
        CParam::Text,
        CParam::Handle(CHandleId(0)),
        CParam::NoArg,
    ];
    for param in params {
        let name = match param {
            CParam::Int(_) => "Int",
            CParam::Float => "Float",
            CParam::UnboxedArray => "UnboxedArray",
            CParam::MutUnboxedArray => "MutUnboxedArray",
            CParam::Text => "Text",
            CParam::Handle(_) => "Handle",
            CParam::NoArg => "NoArg",
        };
        let _ = writeln!(out, "encode c_param_class({name})={}", c_param_class(param));
    }
    let rets = [
        CRet::Void,
        CRet::Int(CInt::I64),
        CRet::Float,
        CRet::Handle(CHandleId(0)),
    ];
    for ret in rets {
        let name = match ret {
            CRet::Void => "Void",
            CRet::Int(_) => "Int",
            CRet::Float => "Float",
            CRet::Handle(_) => "Handle",
        };
        let _ = writeln!(out, "encode c_ret_class({name})={}", c_ret_class(ret));
    }
    // `eml_extern`の符号。コンパイラがコードに書き、ライブラリの`eml_x_c_narrow`が`CInt::from_code`で読む
    for int in [CInt::I64, CInt::I32, CInt::SizeT] {
        let name = match int {
            CInt::I64 => "I64",
            CInt::I32 => "I32",
            CInt::SizeT => "SizeT",
        };
        let _ = writeln!(out, "encode CInt::code({name})={}", int.code());
    }
}

/// 標準ライブラリのデータの型のタグと番号のうち、実行系の本体が値を作るか読むときに使うもの。標準ライブラリはコンパイラに組み込まれ、
/// 本体はライブラリにあるので、並びを変えたら識別子も変わらなければならない。
fn tags(out: &mut String) {
    use crate::limits::IO_RESOURCE_LIMIT;
    use eml_heap::externs::*;
    use eml_sched::cells::*;
    lines!(out, "tag";
        FALSE, TRUE, LT, EQ, GT,
        IO_NOT_FOUND, IO_PERMISSION_DENIED, IO_NOT_AVAILABLE, IO_NOT_UTF8, IO_OTHER, IO_CANCELLED,
        IO_RESOURCE_LIMIT,
        WOKE, CANCELLED,
        FAST_GO, FAST_WAIT, FAST_YIELD,
        OUTCOME_OK, OUTCOME_LATE, OUTCOME_RESET, OUTCOME_REFUSED, OUTCOME_ADDR_IN_USE,
        OUTCOME_TIMED_OUT, OUTCOME_FAILED,
    );
}

/// 速いモードのエントリを記号の順に書く。
fn entries(out: &mut String) {
    let kind = |kind: crate::Kind| match kind {
        crate::Kind::I64 => 'i',
        crate::Kind::F64 => 'f',
    };
    let mut rows: Vec<String> = crate::entries::<Fast>()
        .map(|entry| {
            let crate::Entry {
                symbol,
                address: _,
                params,
                result,
                class,
            } = *entry;
            let params: String = params.iter().copied().map(kind).collect();
            let params = if params.is_empty() {
                "-".into()
            } else {
                params
            };
            let result = result.map_or('-', kind);
            format!("entry {symbol} {params} {result} {}", class.name())
        })
        .collect();
    rows.sort();
    for row in rows {
        let _ = writeln!(out, "{row}");
    }
}

/// `eml_extern`の表の行を、表の順に書く。行の型は`..`なしで分解するので、欄が増えるとコンパイルの誤りになる。
fn externs(out: &mut String) {
    for &item in Extern::ALL {
        let FunctionRow {
            name,
            params,
            ret,
            param_marks,
            ret_mark,
            purity,
            faults,
            writes,
            borrowed,
            with_args,
            held,
        } = *item.row();
        let _ = writeln!(
            out,
            "extern fn {name} params={params:?} ret={ret:?} param_marks={param_marks:?} \
             ret_mark={ret_mark:?} purity={purity:?} faults={faults} writes={writes} \
             borrowed={borrowed:?} with_args={with_args:?} held={held:?}"
        );
    }
    for &item in ExternType::ALL {
        let TypeRow {
            name,
            linearity,
            params,
            kind_follows_params,
            repr,
            address,
        } = item.row();
        let address = match address {
            Some(Address { made_by, used_by }) => {
                format!("made_by={made_by:?} used_by={used_by:?}")
            }
            None => "-".into(),
        };
        let _ = writeln!(
            out,
            "extern type {name} linearity={linearity:?} params={params} \
             kind_follows_params={kind_follows_params} repr={repr:?} address={address}"
        );
    }
    for &item in ExternEffect::ALL {
        let EffectRow { name, multiplicity } = item.row();
        let _ = writeln!(out, "extern effect {name} multiplicity={multiplicity:?}");
    }
    for &item in RuntimeEntry::ALL {
        let _ = writeln!(
            out,
            "extern entry {} params={:?} ret={:?}",
            item.name(),
            item.params(),
            item.ret()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{ID, MARK, SYMBOL, id_of, text};

    #[test]
    fn the_id_is_the_hash_of_the_text() {
        let id = id_of(&text());
        assert_eq!(
            abi_id!(),
            id,
            "the ABI text changed: paste \"{id}\" into `abi_id!` in crates/eml_runtime/src/abi.rs"
        );
        let source = env!("EML_RUNTIME_SOURCE");
        assert!(
            source.len() == 16
                && source
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        );
        assert_eq!(ID, format!("{id}_{source}"));
        assert_eq!(SYMBOL, format!("eml_abi_{ID}"));
    }

    #[test]
    fn the_text_has_one_line_per_fact() {
        let text = text();
        let mut lines: Vec<&str> = text.lines().collect();
        let all = lines.len();
        lines.sort_unstable();
        lines.dedup();
        assert_eq!(lines.len(), all, "a line of the ABI text repeats");
        assert!(text.starts_with("eml "));
        assert_eq!(MARK, 0);
    }
}
