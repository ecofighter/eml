//! 構築子、欄、タグと文字列の`switch`、箱、読み込み時の値 (docs/spec/native.md の「値と定数」、docs/spec/native.md の
//! 「データ」)。JITしたコードにエントリのstubを通して入るので、Miriでは流さない。
#![cfg(not(miri))]
use eml_cabi::Linked;
use eml_heap::{Ctx, Fast, Kind, Word, layout};
use eml_io::Clock;
use eml_jit::{Arg, NativeMachine};
use eml_runtime::RunConfig;
use eml_runtime::image::{DATUM_BIG_INT, DATUM_EMPTY_MUT_ARRAY, DATUM_FLOAT, DATUM_STRING};

use crate::common::native::{
    Lin, Visit, agree, agree_lowered, agree_on, agree_source, call, call_visited, clif, host,
    lin_bit, native, native_lowered, program, visit,
};

const MAIN: &str = "fn entry$main() -> unit {\n  return ()\n}\n";

/// 63ビットに収まる`int`の端。
const MAX_IMM: i64 = Word::MAX_INT;
const MIN_IMM: i64 = Word::MIN_INT;

#[test]
fn con_and_unpack_round_trip_every_field_kind() {
    // 走査する語 (`obj`、`tobj`) と生の語 (`int`、`float`、`enum`) を交互に宣言するので、欄の位置は宣言の順と違う
    let text = format!(
        "\
layout R {{ R(int, obj, float, tobj, enum) }}
entry entry$main
{MAIN}fn f(n.0: int, x.1: float, c.2: enum) -> (int, float, enum, int, enum) {{
  let s.3: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let b.4: tobj = box n.0
  let r.5: obj = con R #0(n.0, s.3, x.1, b.4, c.2)
  unpack r.5 R #0(m.6: int, t.7: obj, y.8: float, k.9: tobj, d.10: enum)
  let u.11: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let e.12: enum = extern \"core.Prelude.Eq String.==\"(t.7, u.11)
  let j.13: int = unbox k.9
  decref u.11
  decref r.5
  return (m.6, y.8, d.10, j.13, e.12)
}}
"
    );
    let nan = f64::from_bits(0xfff8_0000_dead_beef);
    for (n, x, c) in [
        (0, 0.0, 0),
        (-7, -0.0, 1),
        (i64::MIN, f64::INFINITY, 2),
        (i64::MAX, nan, 0),
        (MAX_IMM, 1.5, 1),
    ] {
        let got = call(&text, "f", &[Arg::I64(n), Arg::F64(x), Arg::I64(c)]);
        let [m, Arg::F64(y), d, j, e] = got[..] else {
            panic!("{got:?}")
        };
        assert_eq!(
            [m, d, j, e],
            [Arg::I64(n), Arg::I64(c), Arg::I64(n), Arg::I64(1)]
        );
        assert_eq!(y.to_bits(), x.to_bits());
    }
}

#[test]
fn a_constructor_with_255_scanned_fields() {
    // 走査する語が255個の形は、ペイロードの先頭に数の語を持つので、どの欄も1語ずれる (docs/spec/object-model.md の
    // 「語の位置」)
    let mut text = "layout W { W(".to_string();
    text += &vec!["tobj"; 255].join(", ");
    text += &format!(", int) }}\nentry entry$main\n{MAIN}");
    text += "fn f(n.0: int, m.1: int) -> (int, int, int, int) {\n";
    text += "  let a.2: tobj = box n.0\n  let z.3: tobj = box n.0\n";
    for i in 1..254 {
        text += &format!("  let b{i}.{}: tobj = box {}\n", 3 + i, i * 3);
    }
    let fields: Vec<String> = std::iter::once("a.2".to_string())
        .chain((1..254).map(|i| format!("b{i}.{}", 3 + i)))
        .chain(["z.3".to_string(), "m.1".to_string()])
        .collect();
    text += &format!("  let w.300: obj = con W #0({})\n", fields.join(", "));
    let bound: Vec<String> = (0..255)
        .map(|i| format!("f{i}.{}: tobj", 400 + i))
        .chain(["r.700: int".to_string()])
        .collect();
    text += &format!("  unpack w.300 W #0({})\n", bound.join(", "));
    text += "  let p.701: int = unbox f0.400\n  let q.702: int = unbox f128.528\n";
    text += "  let s.703: int = unbox f254.654\n  decref w.300\n";
    text += "  return (p.701, q.702, s.703, r.700)\n}\n";
    for n in [7, i64::MIN] {
        assert_eq!(
            call(&text, "f", &[Arg::I64(n), Arg::I64(-3)]),
            [Arg::I64(n), Arg::I64(128 * 3), Arg::I64(n), Arg::I64(-3)]
        );
    }
}

#[test]
fn switch_on_enum_obj_and_tobj() {
    let text = format!(
        "\
layout Color {{ Red, Green, Blue }}
layout Shape {{ Dot(int), Pair(int, float) }}
layout Opt {{ None, Some(int), Both(int, obj) }}
entry entry$main
{MAIN}fn color(c.0: enum) -> int {{
  switch c.0 Color {{ #0 -> b1, #2 -> b2, _ -> b3 }}
b1:
  return 10
b2:
  return 12
b3:
  return 11
}}
fn shape(k.0: int, n.1: int) -> int {{
  switch k.0 {{ 0 -> b1, _ -> b2 }}
b1:
  let d.2: obj = con Shape #0(n.1)
  jump b3(d.2)
b2:
  let p.3: obj = con Shape #1(k.0, 2.5)
  jump b3(p.3)
b3(v.4: obj):
  switch v.4 Shape {{ #0(a.5: int) -> b4, #1(b.6: int, x.7: float) -> b5 }}
b4:
  decref v.4
  return a.5
b5:
  decref v.4
  return b.6
}}
fn opt(k.0: int, n.1: int) -> int {{
  switch k.0 {{ 0 -> b1, 1 -> b2, _ -> b3 }}
b1:
  jump b4(#0)
b2:
  let s.2: tobj = con Opt #1(n.1)
  jump b4(s.2)
b3:
  let t.3: obj = extern \"core.Prelude.Show Int.show\"(n.1)
  let w.4: tobj = con Opt #2(k.0, t.3)
  jump b4(w.4)
b4(o.5: tobj):
  switch o.5 Opt {{ #0 -> b5, #1(m.6: int) -> b6, #2(j.7: int, u.8: obj) -> b7 }}
b5:
  decref o.5
  return -1
b6:
  decref o.5
  return m.6
b7:
  decref o.5
  return j.7
}}
"
    );
    for (c, want) in [(0, 10), (1, 11), (2, 12)] {
        assert_eq!(call(&text, "color", &[Arg::I64(c)]), [Arg::I64(want)]);
    }
    for (k, want) in [(0, 9), (5, 5)] {
        assert_eq!(
            call(&text, "shape", &[Arg::I64(k), Arg::I64(9)]),
            [Arg::I64(want)]
        );
    }
    for (k, want) in [(0, -1), (1, 9), (2, 2)] {
        assert_eq!(
            call(&text, "opt", &[Arg::I64(k), Arg::I64(9)]),
            [Arg::I64(want)]
        );
    }
}

#[test]
fn box_and_unbox_int_float_enum() {
    let text = format!(
        "entry entry$main
{MAIN}\
fn f(n.0: int, x.1: float, c.2: enum) -> (int, float, enum) {{
  let a.3: tobj = box n.0
  let b.4: tobj = box x.1
  let d.5: tobj = box c.2
  let m.6: int = unbox a.3
  let y.7: float = unbox b.4
  let e.8: enum = unbox d.5
  decref a.3
  decref b.4
  decref d.5
  return (m.6, y.7, e.8)
}}
"
    );
    let nan = f64::from_bits(0x7ff4_0000_0000_0001);
    for (n, x, c) in [
        (0, 0.0, 0),
        (-1, -0.0, 1),
        (MAX_IMM, f64::NEG_INFINITY, 2),
        (MAX_IMM + 1, nan, 3),
        (i64::MIN, f64::MIN_POSITIVE, 0),
        (i64::MAX, -2.25, 1),
    ] {
        let got = call(&text, "f", &[Arg::I64(n), Arg::F64(x), Arg::I64(c)]);
        let [m, Arg::F64(y), e] = got[..] else {
            panic!("{got:?}")
        };
        assert_eq!([m, e], [Arg::I64(n), Arg::I64(c)]);
        assert_eq!(y.to_bits(), x.to_bits());
    }
}

/// 箱にした語の見え方。即値ならその語、物体なら種類と値と数である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Boxed {
    Immediate(usize),
    Object { kind: Kind, value: i64, rc: i32 },
}

/// 代役の記録。`ints`のそれぞれについて、生成したコードの箱と`Heap::alloc_int`の箱を`seen`に足す。
struct Boxes {
    ints: Vec<i64>,
    seen: Vec<(i64, Boxed, Boxed, bool)>,
}

/// 箱`w`の見え方。
///
/// # Safety
/// 代役の中で、受け取った`ctx`で呼ぶ。`w`は即値か、このヒープの生きている物体である。
unsafe fn boxed(ctx: *mut Ctx<Fast>, w: Word, ok: &mut bool) -> Boxed {
    if w.is_imm() {
        return Boxed::Immediate(w.bits());
    }
    // SAFETY: 呼ぶ側の約束
    unsafe {
        let heap = (*ctx).heap_mut();
        let kind = heap.meta(w).map(|meta| meta.kind());
        let value = heap.unbox_int(w);
        *ok &= kind.is_ok() && value.is_ok();
        // `Word`は`*mut ()`の透明な包みなので、この変換はポインタの出所を保つ
        let header = std::mem::transmute::<Word, *mut ()>(w);
        Boxed::Object {
            kind: kind.unwrap_or(Kind::Data),
            value: value.unwrap_or(0),
            rc: header
                .wrapping_byte_add(layout::RC_BYTE)
                .cast::<i32>()
                .read(),
        }
    }
}

/// 代役。`int`ごとに試す関数で箱を作り、対の箱を`Heap::alloc_int`で作って、両方の見え方を記録し、両方を手放す。
unsafe fn box_each(ctx: *mut Ctx<Fast>, visit: &mut Visit<Boxes>) {
    for n in visit.record.ints.clone() {
        let mut ok = true;
        // SAFETY: 代役の中で、受け取った`ctx`で呼び、関数の呼び出しをまたいで`ctx`への参照を持たない
        let (native, heap) = unsafe {
            let mut argv = [n as u64];
            call_visited(ctx, visit, &mut argv);
            let a = argv.as_ptr().cast::<Word>().read();
            let b = (*ctx).heap_mut().alloc_int(n);
            let seen = (boxed(ctx, a, &mut ok), boxed(ctx, b, &mut ok));
            ok &= (*ctx).heap_mut().decref(a).is_ok();
            ok &= (*ctx).heap_mut().decref(b).is_ok();
            seen
        };
        visit.record.seen.push((n, native, heap, ok));
    }
}

#[test]
fn boxing_an_int_agrees_with_the_heap() {
    let text = format!(
        "entry entry$main\n{MAIN}fn box_int(n.0: int) -> tobj {{\n  let b.1: tobj = box n.0\n  return b.1\n}}\n"
    );
    let ints = vec![
        MAX_IMM,
        MAX_IMM + 1,
        MIN_IMM,
        MIN_IMM - 1,
        i64::MIN,
        i64::MAX,
    ];
    let record = Boxes {
        ints: ints.clone(),
        seen: Vec::new(),
    };
    let (finished, record) = visit(&text, "box_int", box_each, record);
    finished.unwrap_or_else(|error| panic!("{error}"));
    let want: Vec<(i64, Boxed, Boxed, bool)> = ints
        .iter()
        .map(|&n| {
            let boxed = if (MIN_IMM..=MAX_IMM).contains(&n) {
                Boxed::Immediate(Word::imm(n).bits())
            } else {
                Boxed::Object {
                    kind: Kind::BigInt,
                    value: n,
                    rc: 1,
                }
            };
            (n, boxed, boxed, true)
        })
        .collect();
    assert_eq!(record.seen, want);
}

/// `text`を読み込んだマシンの`Image.data`の行。種類、中身、文字列である。
fn data_rows(text: &str) -> Vec<(u32, u64, String)> {
    let mut machine = NativeMachine::new(&RunConfig::new(Clock::virtual_time()), host());
    machine
        .load(&program(text), &Linked::default())
        .unwrap_or_else(|error| panic!("{error:?}"));
    let image = machine.image().expect("a program is loaded");
    // SAFETY: 表はマシンのもので、マシンが生きている間変わらない
    let rows = unsafe { image.data.as_slice() }
        .iter()
        // SAFETY: 上と同じ
        .map(|row| (row.kind, row.bits, unsafe { row.text.as_str() }.to_string()))
        .collect();
    machine.close();
    rows
}

#[test]
fn a_big_int_constant_and_a_float_box_constant() {
    // 63ビットに収まらない`int`と`float`の箱の定数は、凍結した領域の不死の物体である。`decref`はそれを解放しない
    let text = format!(
        "entry entry$main
{MAIN}\
fn f() -> (int, int, float, int) {{
  let a.0: tobj = box 4611686018427387904
  let b.1: tobj = box -9223372036854775808
  let c.2: tobj = box -2.5
  let d.3: tobj = box 5
  let m.4: int = unbox a.0
  let n.5: int = unbox b.1
  let x.6: float = unbox c.2
  let k.7: int = unbox d.3
  decref a.0
  decref b.1
  decref c.2
  decref d.3
  return (m.4, n.5, x.6, k.7)
}}
"
    );
    assert_eq!(
        call(&text, "f", &[]),
        [
            Arg::I64(1 << 62),
            Arg::I64(i64::MIN),
            Arg::F64(-2.5),
            Arg::I64(5)
        ]
    );
    // 即値に収まる`5`は読み込み時の値を持たない
    let mut rows = data_rows(&text);
    rows.sort();
    assert_eq!(
        rows,
        [
            (DATUM_BIG_INT, 1 << 62, String::new()),
            (DATUM_BIG_INT, i64::MIN as u64, String::new()),
            (DATUM_FLOAT, (-2.5f64).to_bits(), String::new()),
        ]
    );
}

#[test]
fn equal_constants_share_a_symbol() {
    let text = format!(
        "entry entry$main
{MAIN}\
fn f() -> enum {{
  let s.0: obj = const \"hi\"
  let t.1: obj = const \"there\"
  let a.2: tobj = box 4611686018427387904
  let e.3: enum = extern \"core.Prelude.Eq String.==\"(s.0, t.1)
  decref s.0
  decref t.1
  decref a.2
  return e.3
}}
fn g() -> int {{
  let s.0: obj = const \"hi\"
  let a.1: tobj = box 4611686018427387904
  let b.2: tobj = box 4611686018427387904
  let c.3: tobj = box 0.5
  let m.4: int = unbox b.2
  decref s.0
  decref a.1
  decref b.2
  decref c.3
  return m.4
}}
"
    );
    assert_eq!(call(&text, "f", &[]), [Arg::I64(0)]);
    assert_eq!(call(&text, "g", &[]), [Arg::I64(1 << 62)]);
    let mut rows = data_rows(&text);
    rows.sort();
    assert_eq!(
        rows,
        [
            (DATUM_STRING, 0, "hi".to_string()),
            (DATUM_STRING, 0, "there".to_string()),
            (DATUM_BIG_INT, 1 << 62, String::new()),
            (DATUM_FLOAT, 0.5f64.to_bits(), String::new()),
        ]
    );
    // どちらの関数も、同じ中身の値を同じ名前の記号から読む
    for function in ["f", "g"] {
        let clif = clif(&text, function);
        for symbol in ["%s:hi", "%i:4611686018427387904"] {
            assert!(clif.contains(symbol), "{function} reads {symbol}:\n{clif}");
        }
    }
}

#[test]
fn a_long_string_does_not_lengthen_the_text_of_its_function() {
    let clif_of = |n: usize| {
        let text = format!(
            "entry entry$main\n{MAIN}fn f() -> unit {{\n  let s.0: obj = const \"{}\"\n  let u.1: unit = extern std.Prelude.println(s.0)\n  return u.1\n}}\n",
            "a".repeat(n)
        );
        clif(&text, "f")
    };
    let [short, long] = [1_000, 10_000].map(clif_of);
    assert_eq!(short.len(), long.len());
    assert_ne!(short, long);
}

const SAME: &str = "\
fn f() -> unit {
  let s.0: obj = const \"same\"
  let a.1: tobj = box 4611686018427387904
  let c.2: tobj = box 0.25
  let u.3: unit = extern std.Prelude.println(s.0)
  decref a.1
  decref c.2
  return u.3
}
";

#[test]
fn a_function_with_constants_has_the_same_code_in_two_programs() {
    let alone = format!("entry entry$main\n{MAIN}{SAME}");
    // ほかの関数は、それぞれ自分の定数を持つので、`f`の記号はmoduleの中で後に宣言される
    let others: String = (0..10)
        .map(|i| {
            format!(
                "fn g{i}() -> unit {{\n  \
                 let s.0: obj = const \"g{i}\"\n  \
                 let a.1: tobj = box {}\n  \
                 let c.2: tobj = box {i}.5\n  \
                 decref a.1\n  decref c.2\n  \
                 let u.3: unit = extern std.Prelude.println(s.0)\n  \
                 return u.3\n}}\n",
                (1i64 << 62) + i
            )
        })
        .collect();
    let after = format!("entry entry$main\n{MAIN}{others}{SAME}");
    assert_eq!(clif(&alone, "f"), clif(&after, "f"));
}

#[test]
fn two_adjacent_keys_take_each_edge() {
    // 隣り合う2つの鍵の`switch`は2回の比較と分岐になる。負の鍵と`i64`の端の鍵でも、各caseと`default`に行く
    // (docs/spec/native.mdの「関数の形」)
    let text = "\
layout C { A, B, D }
entry entry$main
fn low(n.0: int) -> int {
  switch n.0 { -1 -> b1, 0 -> b2, _ -> b3 }
b1:
  return 10
b2:
  return 20
b3:
  return 30
}
fn high(n.0: int) -> int {
  switch n.0 { 9223372036854775806 -> b1, 9223372036854775807 -> b2, _ -> b3 }
b1:
  return 11
b2:
  return 21
b3:
  return 31
}
fn tag(c.0: enum) -> int {
  switch c.0 C { #0 -> b1, #1 -> b2, _ -> b3 }
b1:
  return 12
b2:
  return 22
b3:
  return 32
}
fn show(n.0: int) -> unit {
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let u.2: unit = extern std.Prelude.println(s.1)
  return u.2
}
fn entry$main() -> unit {
  let a.0: int = call low(-1)
  let u.1: unit = call show(a.0)
  let b.2: int = call low(0)
  let u.3: unit = call show(b.2)
  let c.4: int = call low(1)
  let u.5: unit = call show(c.4)
  let d.6: int = call high(9223372036854775806)
  let u.7: unit = call show(d.6)
  let e.8: int = call high(9223372036854775807)
  let u.9: unit = call show(e.8)
  let f.10: int = call high(0)
  let u.11: unit = call show(f.10)
  let g.12: int = call tag(#0)
  let u.13: unit = call show(g.12)
  let h.14: int = call tag(#1)
  let u.15: unit = call show(h.14)
  let i.16: int = call tag(#2)
  let u.17: unit = call show(i.16)
  return u.17
}
";
    agree(text);
    assert_eq!(
        native(text),
        ("10\n20\n30\n11\n21\n31\n12\n22\n32\n".to_string(), Ok(None))
    );
}

#[test]
fn a_string_switch_compares_in_order() {
    // 比べるのは中身なので、実行時に作った`"ab"`も定数の`"ab"`のcaseに合う
    let text = "\
entry entry$main
fn pick(borrowed s.0: obj) -> int {
  switch s.0 { \"a\" -> b1, \"ab\" -> b2, \"\" -> b3, _ -> b4 }
b1:
  return 1
b2:
  return 2
b3:
  return 3
b4:
  return 4
}
fn show(n.0: int) -> unit {
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let u.2: unit = extern std.Prelude.println(s.1)
  return u.2
}
fn try(borrowed s.0: obj) -> unit {
  let n.1: int = call pick(s.0)
  let u.2: unit = call show(n.1)
  return u.2
}
fn entry$main() -> unit {
  let a.0: obj = const \"a\"
  let u.1: unit = call try(a.0)
  let b.2: obj = const \"ab\"
  let v.3: unit = call try(b.2)
  let c.4: obj = const \"\"
  let w.5: unit = call try(c.4)
  let d.6: obj = const \"b\"
  let x.7: unit = call try(d.6)
  let e.8: obj = extern core.Prelude.++(a.0, d.6)
  let y.9: unit = call try(e.8)
  decref b.2
  decref c.4
  decref e.8
  return y.9
}
";
    agree(text);
    assert_eq!(native(text), ("1\n2\n3\n4\n2\n".to_string(), Ok(None)));
    // verifierは同じcaseを2回書かせないので、順は結果に現れない。下ろしは各caseの定数を、比べる所で初めて名指すので、
    // CLIFの記号の宣言の順が比べる順である
    let clif = clif(text, "pick");
    let order: Vec<&str> = clif
        .lines()
        .filter_map(|line| line.split("symbol colocated %s:").nth(1))
        .collect();
    assert_eq!(order, ["a", "ab", ""], "{clif}");
}

#[test]
fn a_case_of_several_patterns_takes_each_of_them() {
    // 振り分けのパスが作る形(docs/spec/lir.mdの「`switch`の振り分け」)。どのパターンもcaseのブロックへ進み、合う
    // caseのない値は`default`へ進む
    let text = "\
layout C { A, B, D }
entry entry$main
fn int(n.0: int) -> int {
  switch n.0 { 0 | 1 | -2 -> b1, 3 -> b2, _ -> b3 }
b1:
  return 10
b2:
  return 20
b3:
  return 30
}
fn tag(c.0: enum) -> int {
  switch c.0 C { #0 | #2 -> b1, _ -> b2 }
b1:
  return 11
b2:
  return 21
}
fn str(borrowed s.0: obj) -> int {
  switch s.0 { \"a\" | \"b\" -> b1, _ -> b2 }
b1:
  return 12
b2:
  return 22
}
fn show(n.0: int) -> unit {
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let u.2: unit = extern std.Prelude.println(s.1)
  return u.2
}
fn entry$main() -> unit {
  let a.0: int = call int(1)
  let u.1: unit = call show(a.0)
  let b.2: int = call int(-2)
  let u.3: unit = call show(b.2)
  let c.4: int = call int(3)
  let u.5: unit = call show(c.4)
  let d.6: int = call int(2)
  let u.7: unit = call show(d.6)
  let e.8: int = call tag(#2)
  let u.9: unit = call show(e.8)
  let f.10: int = call tag(#1)
  let u.11: unit = call show(f.10)
  let s.12: obj = const \"b\"
  let g.13: int = call str(s.12)
  let u.14: unit = call show(g.13)
  let t.15: obj = const \"c\"
  let h.16: int = call str(t.15)
  let u.17: unit = call show(h.16)
  decref s.12
  decref t.15
  return u.17
}
";
    agree(text);
    assert_eq!(
        native(text),
        ("10\n10\n20\n30\n11\n21\n12\n22\n".to_string(), Ok(None))
    );
}

/// 合うcaseも`default`もない値は、どちらのモードでも内部の誤りで止まる(docs/spec/lir.mdの「エンジンの約束」のR-19)。
/// 継ぎ目から読むLIRはこの形を持ちうる。
#[test]
fn a_value_without_a_case_stops_with_an_internal_error() {
    let switches = [
        ("n.0: int", "switch n.0 { 0 | 1 -> b1, 3 -> b2 }", "7"),
        (
            "borrowed s.0: obj",
            "switch s.0 { \"a\" | \"b\" -> b1, \"c\" -> b2 }",
            "s.9",
        ),
        (
            "borrowed c.0: tobj",
            "switch c.0 Option { #0 -> b1, #1(x.1: tobj) -> b2 }",
            "#2",
        ),
        (
            "c.0: enum",
            "switch c.0 C { #0 | #1 -> b1, #3 -> b2 }",
            "#2",
        ),
        ("n.0: int", "switch 5 { 0 | 1 -> b1, 3 -> b2 }", "7"),
    ];
    for (param, switch, argument) in switches {
        let text = format!(
            "\
layout C {{ A, B, D, E }}
layout Option {{ None, Some(tobj), Other }}
entry entry$main
fn f({param}) -> int {{
  {switch}
b1:
  return 1
b2:
  return 2
}}
fn entry$main() -> unit {{
  let s.9: obj = const \"d\"
  let r.10: int = call f({argument})
  decref s.9
  return ()
}}
"
        );
        assert_eq!(
            agree_on(&text, host),
            // エントリはコードの番地を受けないので、誤りは関数を名指さない(docs/spec/native.mdの「`Image`」)
            Err(
                "internal error: a switch has no case for its value in `<native code>`".to_string()
            ),
            "{switch}"
        );
    }
}

/// 振り分けのパスが分ける`switch`を持つプログラム(docs/spec/lir.mdの「`switch`の振り分け」)。`f`は`ARMS`本の腕の
/// `switch`で、腕kは`f`の始めに作る文字列のうちk番目の2つだけを`keep`に渡す。どの文字列も1本の腕でしか生きない
/// ので、腕の入口で手放す数は腕の数の2乗になり、パスは`switch`を分ける。`tag`が真なら、`switch`は`T`のタグで分け、
/// `default`を持たず、腕kは`#k`のフィールドに`k`を足して返す。`T`の最後の構築子`#ARMS`にはcaseがない。偽なら
/// 文字列で分け、腕kは`"k0"`、`"k1"`…のk番目で`k`を返し、`default`は`99`を返す。`entry$main`は`arguments`のそれぞれで`f`を呼び、
/// 結果を1行ずつ書く。引数は、`#`で始まればそのままの値で、ほかは値を作る式である。
fn split_switch(tag: bool, arguments: &[String]) -> String {
    const ARMS: usize = 16;
    let strings = 2 * ARMS;
    let mut text = String::new();
    let constructors: Vec<String> = (0..ARMS).map(|k| format!("K{k}(int)")).collect();
    text.push_str(&format!(
        "layout T {{ {}, Z }}\nentry entry$main\n",
        constructors.join(", ")
    ));
    text.push_str("fn keep(s.0: obj) -> int {\n  return 1\n}\n");
    text.push_str(if tag {
        "fn f(c.0: tobj) -> int {\n"
    } else {
        "fn f(c.0: obj) -> int {\n"
    });
    for i in 1..=strings {
        text.push_str(&format!("  let s.{i}: obj = const \"a\"\n"));
    }
    let field = |k: usize| strings + 1 + k;
    let cases: Vec<String> = (0..ARMS)
        .map(|k| {
            if tag {
                format!("#{k}(x.{}: int) -> b{}", field(k), k + 1)
            } else {
                format!("\"k{k}\" -> b{}", k + 1)
            }
        })
        .collect();
    if tag {
        text.push_str(&format!("  switch c.0 T {{ {} }}\n", cases.join(", ")));
    } else {
        text.push_str(&format!(
            "  switch c.0 {{ {}, _ -> b{} }}\n",
            cases.join(", "),
            ARMS + 1
        ));
    }
    let mut next = field(ARMS);
    for k in 0..ARMS {
        text.push_str(&format!("b{}:\n", k + 1));
        for j in [2 * k + 1, 2 * k + 2] {
            text.push_str(&format!("  let r.{next}: int = call keep(s.{j})\n"));
            next += 1;
        }
        if tag {
            text.push_str(&format!(
                "  let y.{next}: int = extern \"core.Prelude.Num Int.+\"(x.{}, {k})\n  return y.{next}\n",
                field(k)
            ));
            next += 1;
        } else {
            text.push_str(&format!("  return {k}\n"));
        }
    }
    if !tag {
        text.push_str(&format!("b{}:\n  return 99\n", ARMS + 1));
    }
    text.push_str("}\nfn entry$main() -> unit {\n");
    let mut next = 0;
    for argument in arguments {
        let value = if argument.starts_with('#') {
            argument.clone()
        } else {
            let ty = if tag { "tobj" } else { "obj" };
            text.push_str(&format!("  let a.{next}: {ty} = {argument}\n"));
            format!("a.{next}")
        };
        let (r, n, u) = (next + 1, next + 2, next + 3);
        text.push_str(&format!(
            "  let r.{r}: int = call f({value})\n  let n.{n}: obj = extern \"core.Prelude.Show Int.show\"(r.{r})\n  let u.{u}: unit = extern std.Prelude.println(n.{n})\n"
        ));
        next += 4;
    }
    text.push_str("  return ()\n}\n");
    text
}

/// `f`の`switch`を、振り分けのパスが分けたことを確かめる。分けた`switch`は節点のブロックを足す。
fn assert_split(text: &str) {
    let blocks = |last| {
        let mut program = eml_lir::text::read(text).unwrap_or_else(|error| panic!("{error}"));
        eml_lir::passes_until(&mut program, last);
        let f = program
            .functions
            .iter()
            .find(|function| function.name == "f");
        f.expect("the program has `f`").blocks.len()
    };
    assert!(
        blocks(eml_lir::Pass::Dispatch) > blocks(eml_lir::Pass::Borrow),
        "the pass splits the switch of `f`"
    );
}

#[test]
fn a_split_tag_switch_takes_the_case_of_each_tag() {
    // 葉は一部のタグだけのcaseを持ち、`default`を持たない。どのタグも元の`switch`と同じ腕に着き、フィールドを読む
    let arguments: Vec<String> = (0..16)
        .map(|k| format!("con T #{k}({})", 100 * k))
        .collect();
    let text = split_switch(true, &arguments);
    assert_split(&text);
    agree_lowered(&text);
    let expected: String = (0..16).map(|k| format!("{}\n", 101 * k)).collect();
    assert_eq!(native_lowered(&text), (expected, Ok(None)));
}

#[test]
fn a_split_tag_switch_stops_on_a_tag_without_a_case() {
    // caseのない`#16`は、どの葉でもcaseに合わず、止まる入口に着く(docs/spec/native.mdの「データ」)
    let text = split_switch(true, &["#16".to_string()]);
    assert_split(&text);
    agree_lowered(&text);
    assert_eq!(
        native_lowered(&text),
        (
            String::new(),
            Err(
                "internal error: a switch has no case for its value in `<native code>`".to_string()
            )
        )
    );
}

#[test]
fn a_split_string_switch_takes_the_case_of_each_string() {
    // 文字列の葉は一部の文字列だけを比べ、右端の葉だけが`default`を持つ
    let mut arguments: Vec<String> = (0..16).map(|k| format!("const \"k{k}\"")).collect();
    arguments.push("const \"zz\"".to_string());
    let text = split_switch(false, &arguments);
    assert_split(&text);
    agree_lowered(&text);
    let mut expected: String = (0..16).map(|k| format!("{k}\n")).collect();
    expected.push_str("99\n");
    assert_eq!(native_lowered(&text), (expected, Ok(None)));
}

const LINS: &str = "\
layout P { P(int) }
entry entry$main
fn entry$main() -> unit {
  return ()
}
fn unr(n.0: int) -> obj {
  let p.1: obj = con P #0(n.0)
  return p.1
}
fn lin(n.0: int) -> obj lin {
  let p.1: obj lin = con P #0(n.0)
  return p.1
}
";

#[test]
fn a_constructor_carries_the_mark_of_its_variable() {
    // `con`の`lin`の引数は束縛する変数の印で、物体の`lin`ビットになる
    for (name, lin) in [("unr", false), ("lin", true)] {
        let (finished, record) = visit(LINS, name, lin_bit, Lin { seen: None });
        finished.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(record.seen, Some((lin, true)), "{name}");
    }
}

/// 代役の記録。試す関数が返した空の`MutArray`の長さと、不死かどうかである。
struct Empty {
    length: Option<i64>,
    immortal: bool,
}

/// 代役。試す関数を呼び、返った語を調べて手放す。
unsafe fn inspect_empty(ctx: *mut Ctx<Fast>, visit: &mut Visit<Empty>) {
    // SAFETY: 代役の中で、受け取った`ctx`で呼び、関数の呼び出しをまたいで`ctx`への参照を持たない
    unsafe {
        let mut argv = [0u64; 1];
        call_visited(ctx, visit, &mut argv);
        let w = argv.as_ptr().cast::<Word>().read();
        visit.record.length = (*ctx).array_length(w).ok();
        visit.record.immortal = (*ctx).heap_mut().is_immortal(w);
        (*ctx).heap_mut().decref(w).expect("an immortal word");
    }
}

#[test]
fn an_empty_mut_array_is_one_immortal_datum() {
    // 2つの関数が同じ語を返す。語は凍結した領域の不死の物体で、長さは0である。`decref`は解放せず、runはcensusで終わる
    let text = format!(
        "entry entry$main
{MAIN}\
fn f() -> (obj lin, obj lin) {{
  let a.0: obj lin = prim empty_mut_array()
  let b.1: obj lin = call g()
  return (a.0, b.1)
}}
fn g() -> obj lin {{
  let a.0: obj lin = prim empty_mut_array()
  return a.0
}}
"
    );
    let got = call(&text, "f", &[]);
    let [Arg::I64(a), Arg::I64(b)] = got[..] else {
        panic!("{got:?}")
    };
    assert_eq!(a, b);
    let record = Empty {
        length: None,
        immortal: false,
    };
    let (finished, record) = visit(&text, "g", inspect_empty, record);
    finished.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!((record.length, record.immortal), (Some(0), true));
    assert_eq!(
        data_rows(&text),
        [(DATUM_EMPTY_MUT_ARRAY, 0, String::new())]
    );
    for function in ["f", "g"] {
        let clif = clif(&text, function);
        assert!(clif.contains("%a:mut"), "{function} reads a:mut:\n{clif}");
    }
}

/// 走査する語が`n`個の形の`keep`の並び。何も残さない並びも含む。それはtokenを作る`release`だけが書ける。
fn keep_patterns(n: usize) -> Vec<Vec<bool>> {
    let mut patterns = vec![
        vec![false; n],
        vec![true; n],
        (0..n).map(|i| i == 0).collect(),
        (0..n).map(|i| i + 1 == n).collect(),
        (0..n).map(|i| i % 2 == 0).collect(),
        (0..n).map(|i| i % 2 == 1 || n == 1).collect(),
        (0..n).map(|i| i % 3 == 1 || i + 1 == n).collect(),
    ];
    patterns.sort();
    patterns.dedup();
    patterns
}

/// 走査する語が`n`個と生の語が1つの形`W`の、`keep_patterns(n)`の並びごとの`release`を、tokenを作らない形と作る形で
/// 流すプログラム。何も残さない並びは、tokenを作る形だけで流す。各並びで、新しい値を2回手放す。1回目は参照が2つあるので一意でない道を、2回目は一意な道を通る。
/// 残した子は`println`が消費するので、出力が残した子の並びである。
fn keep_program(n: usize) -> String {
    let fields: Vec<&str> = std::iter::repeat_n("obj", n).chain(["int"]).collect();
    let mut text = format!(
        "layout W {{ W({}) }}\nentry entry$main\n",
        fields.join(", ")
    );
    text += "fn make(k.0: int) -> obj {\n";
    for i in 0..n {
        text += &format!(
            "  let s{i}.{}: obj = extern \"core.Prelude.Show Int.show\"({})\n",
            i + 1,
            1000 + i
        );
    }
    let made: Vec<String> = (0..n)
        .map(|i| format!("s{i}.{}", i + 1))
        .chain(["k.0".to_string()])
        .collect();
    text += &format!(
        "  let w.{}: obj = con W #0({})\n  return w.{}\n}}\n",
        n + 1,
        made.join(", "),
        n + 1
    );
    let bound: Vec<String> = (0..n)
        .map(|i| format!("f{i}.{}: obj", i + 1))
        .chain(["m.99: int".to_string()])
        .collect();
    let mut main = "fn entry$main() -> unit {\n".to_string();
    let mut next = 0;
    for (p, keep) in keep_patterns(n).iter().enumerate() {
        let named: Vec<String> = keep
            .iter()
            .enumerate()
            .map(|(i, &kept)| {
                if kept {
                    format!("f{i}.{}", i + 1)
                } else {
                    "_".to_string()
                }
            })
            .chain(["_".to_string()])
            .collect();
        let shown: String = keep
            .iter()
            .enumerate()
            .filter(|&(_, &kept)| kept)
            .map(|(i, _)| {
                format!(
                    "  let u{i}.{}: unit = extern std.Prelude.println(f{i}.{})\n",
                    200 + i,
                    i + 1
                )
            })
            .collect();
        let forms: &[bool] = if keep.contains(&true) {
            &[false, true]
        } else {
            &[true]
        };
        for &token in forms {
            let name = format!("rel{p}{}", if token { "t" } else { "" });
            let release = if token {
                format!(
                    "  let r.100: token = release x.0 W #0({})\n  drop_token r.100\n",
                    named.join(", ")
                )
            } else {
                format!("  release x.0 W #0({})\n", named.join(", "))
            };
            text += &format!(
                "fn {name}(x.0: obj) -> unit {{\n  unpack x.0 W #0({})\n{release}{shown}  return ()\n}}\n",
                bound.join(", ")
            );
            main += &format!(
                "  let w.{a}: obj = call make({p})\n  dup w.{a}\n  let u.{b}: unit = call {name}(w.{a})\n  \
                 let v.{c}: unit = call {name}(w.{a})\n",
                a = next,
                b = next + 1,
                c = next + 2
            );
            next += 3;
        }
    }
    main += "  return ()\n}\n";
    text + &main
}

#[test]
fn keep_patterns_up_to_64_fields_agree_across_modes() {
    // 一意でない道の`eml_rt_release`は、`release`の列の順にヒープの操作を呼ぶ。出力は残した子の並びで、
    // 子を取り違えれば出力が、数を誤ればcensusが違いを見つける (docs/spec/native.mdの「データ」)
    // `n`が0の形は生の欄だけを持ち、tokenを作る`release`が何も残さずに8バイトの0の`k:`を渡す
    let mut seen = String::new();
    for n in [0, 1, 2, 3, 8, 9, 31, 64] {
        let text = keep_program(n);
        agree(&text);
        let (out, end) = native(&text);
        // 出力は行が多いので、1行に並べて固定する
        seen += &format!(
            "n = {n}: {end:?}\n{}\n",
            out.lines().collect::<Vec<_>>().join(" ")
        );
    }
    insta::assert_snapshot!(seen, @"
    n = 0: Ok(None)

    n = 1: Ok(None)
    1000 1000 1000 1000
    n = 2: Ok(None)
    1001 1001 1001 1001 1000 1000 1000 1000 1000 1001 1000 1001 1000 1001 1000 1001
    n = 3: Ok(None)
    1002 1002 1002 1002 1001 1001 1001 1001 1001 1002 1001 1002 1001 1002 1001 1002 1000 1000 1000 1000 1000 1002 1000 1002 1000 1002 1000 1002 1000 1001 1002 1000 1001 1002 1000 1001 1002 1000 1001 1002
    n = 8: Ok(None)
    1007 1007 1007 1007 1001 1004 1007 1001 1004 1007 1001 1004 1007 1001 1004 1007 1001 1003 1005 1007 1001 1003 1005 1007 1001 1003 1005 1007 1001 1003 1005 1007 1000 1000 1000 1000 1000 1002 1004 1006 1000 1002 1004 1006 1000 1002 1004 1006 1000 1002 1004 1006 1000 1001 1002 1003 1004 1005 1006 1007 1000 1001 1002 1003 1004 1005 1006 1007 1000 1001 1002 1003 1004 1005 1006 1007 1000 1001 1002 1003 1004 1005 1006 1007
    n = 9: Ok(None)
    1008 1008 1008 1008 1001 1004 1007 1008 1001 1004 1007 1008 1001 1004 1007 1008 1001 1004 1007 1008 1001 1003 1005 1007 1001 1003 1005 1007 1001 1003 1005 1007 1001 1003 1005 1007 1000 1000 1000 1000 1000 1002 1004 1006 1008 1000 1002 1004 1006 1008 1000 1002 1004 1006 1008 1000 1002 1004 1006 1008 1000 1001 1002 1003 1004 1005 1006 1007 1008 1000 1001 1002 1003 1004 1005 1006 1007 1008 1000 1001 1002 1003 1004 1005 1006 1007 1008 1000 1001 1002 1003 1004 1005 1006 1007 1008
    n = 31: Ok(None)
    1030 1030 1030 1030 1001 1004 1007 1010 1013 1016 1019 1022 1025 1028 1030 1001 1004 1007 1010 1013 1016 1019 1022 1025 1028 1030 1001 1004 1007 1010 1013 1016 1019 1022 1025 1028 1030 1001 1004 1007 1010 1013 1016 1019 1022 1025 1028 1030 1001 1003 1005 1007 1009 1011 1013 1015 1017 1019 1021 1023 1025 1027 1029 1001 1003 1005 1007 1009 1011 1013 1015 1017 1019 1021 1023 1025 1027 1029 1001 1003 1005 1007 1009 1011 1013 1015 1017 1019 1021 1023 1025 1027 1029 1001 1003 1005 1007 1009 1011 1013 1015 1017 1019 1021 1023 1025 1027 1029 1000 1000 1000 1000 1000 1002 1004 1006 1008 1010 1012 1014 1016 1018 1020 1022 1024 1026 1028 1030 1000 1002 1004 1006 1008 1010 1012 1014 1016 1018 1020 1022 1024 1026 1028 1030 1000 1002 1004 1006 1008 1010 1012 1014 1016 1018 1020 1022 1024 1026 1028 1030 1000 1002 1004 1006 1008 1010 1012 1014 1016 1018 1020 1022 1024 1026 1028 1030 1000 1001 1002 1003 1004 1005 1006 1007 1008 1009 1010 1011 1012 1013 1014 1015 1016 1017 1018 1019 1020 1021 1022 1023 1024 1025 1026 1027 1028 1029 1030 1000 1001 1002 1003 1004 1005 1006 1007 1008 1009 1010 1011 1012 1013 1014 1015 1016 1017 1018 1019 1020 1021 1022 1023 1024 1025 1026 1027 1028 1029 1030 1000 1001 1002 1003 1004 1005 1006 1007 1008 1009 1010 1011 1012 1013 1014 1015 1016 1017 1018 1019 1020 1021 1022 1023 1024 1025 1026 1027 1028 1029 1030 1000 1001 1002 1003 1004 1005 1006 1007 1008 1009 1010 1011 1012 1013 1014 1015 1016 1017 1018 1019 1020 1021 1022 1023 1024 1025 1026 1027 1028 1029 1030
    n = 64: Ok(None)
    1063 1063 1063 1063 1001 1004 1007 1010 1013 1016 1019 1022 1025 1028 1031 1034 1037 1040 1043 1046 1049 1052 1055 1058 1061 1063 1001 1004 1007 1010 1013 1016 1019 1022 1025 1028 1031 1034 1037 1040 1043 1046 1049 1052 1055 1058 1061 1063 1001 1004 1007 1010 1013 1016 1019 1022 1025 1028 1031 1034 1037 1040 1043 1046 1049 1052 1055 1058 1061 1063 1001 1004 1007 1010 1013 1016 1019 1022 1025 1028 1031 1034 1037 1040 1043 1046 1049 1052 1055 1058 1061 1063 1001 1003 1005 1007 1009 1011 1013 1015 1017 1019 1021 1023 1025 1027 1029 1031 1033 1035 1037 1039 1041 1043 1045 1047 1049 1051 1053 1055 1057 1059 1061 1063 1001 1003 1005 1007 1009 1011 1013 1015 1017 1019 1021 1023 1025 1027 1029 1031 1033 1035 1037 1039 1041 1043 1045 1047 1049 1051 1053 1055 1057 1059 1061 1063 1001 1003 1005 1007 1009 1011 1013 1015 1017 1019 1021 1023 1025 1027 1029 1031 1033 1035 1037 1039 1041 1043 1045 1047 1049 1051 1053 1055 1057 1059 1061 1063 1001 1003 1005 1007 1009 1011 1013 1015 1017 1019 1021 1023 1025 1027 1029 1031 1033 1035 1037 1039 1041 1043 1045 1047 1049 1051 1053 1055 1057 1059 1061 1063 1000 1000 1000 1000 1000 1002 1004 1006 1008 1010 1012 1014 1016 1018 1020 1022 1024 1026 1028 1030 1032 1034 1036 1038 1040 1042 1044 1046 1048 1050 1052 1054 1056 1058 1060 1062 1000 1002 1004 1006 1008 1010 1012 1014 1016 1018 1020 1022 1024 1026 1028 1030 1032 1034 1036 1038 1040 1042 1044 1046 1048 1050 1052 1054 1056 1058 1060 1062 1000 1002 1004 1006 1008 1010 1012 1014 1016 1018 1020 1022 1024 1026 1028 1030 1032 1034 1036 1038 1040 1042 1044 1046 1048 1050 1052 1054 1056 1058 1060 1062 1000 1002 1004 1006 1008 1010 1012 1014 1016 1018 1020 1022 1024 1026 1028 1030 1032 1034 1036 1038 1040 1042 1044 1046 1048 1050 1052 1054 1056 1058 1060 1062 1000 1001 1002 1003 1004 1005 1006 1007 1008 1009 1010 1011 1012 1013 1014 1015 1016 1017 1018 1019 1020 1021 1022 1023 1024 1025 1026 1027 1028 1029 1030 1031 1032 1033 1034 1035 1036 1037 1038 1039 1040 1041 1042 1043 1044 1045 1046 1047 1048 1049 1050 1051 1052 1053 1054 1055 1056 1057 1058 1059 1060 1061 1062 1063 1000 1001 1002 1003 1004 1005 1006 1007 1008 1009 1010 1011 1012 1013 1014 1015 1016 1017 1018 1019 1020 1021 1022 1023 1024 1025 1026 1027 1028 1029 1030 1031 1032 1033 1034 1035 1036 1037 1038 1039 1040 1041 1042 1043 1044 1045 1046 1047 1048 1049 1050 1051 1052 1053 1054 1055 1056 1057 1058 1059 1060 1061 1062 1063 1000 1001 1002 1003 1004 1005 1006 1007 1008 1009 1010 1011 1012 1013 1014 1015 1016 1017 1018 1019 1020 1021 1022 1023 1024 1025 1026 1027 1028 1029 1030 1031 1032 1033 1034 1035 1036 1037 1038 1039 1040 1041 1042 1043 1044 1045 1046 1047 1048 1049 1050 1051 1052 1053 1054 1055 1056 1057 1058 1059 1060 1061 1062 1063 1000 1001 1002 1003 1004 1005 1006 1007 1008 1009 1010 1011 1012 1013 1014 1015 1016 1017 1018 1019 1020 1021 1022 1023 1024 1025 1026 1027 1028 1029 1030 1031 1032 1033 1034 1035 1036 1037 1038 1039 1040 1041 1042 1043 1044 1045 1046 1047 1048 1049 1050 1051 1052 1053 1054 1055 1056 1057 1058 1059 1060 1061 1062 1063
    ");
}

#[test]
fn the_yielding_struct_program_releases_the_dummy() {
    // UIのプログラム`effects/struct_result_while_yielding.em`は、`pair_of`のyieldの道で`prim dummy()`の値を
    // `release unboxed`で手放す。最適化が形を変えてこの道がなくなれば、このテストが落ちる (docs/spec/lir.md の
    // 「ダミーの値」)
    let source = include_str!("../../../tests/ui/run/effects/struct_result_while_yielding.em");
    let text = eml_lir::text::write(&eml_test_support::erase_origins(&eml_test_support::lir(
        source,
    )));
    let body: Vec<&str> = text
        .split("\nyields fn pair_of(")
        .nth(1)
        .expect("a yielding `pair_of`")
        .lines()
        .take_while(|line| *line != "}")
        .collect();
    let dummies: Vec<&str> = body
        .iter()
        .filter_map(|line| {
            let (var, rhs) = line.trim().strip_prefix("let ")?.split_once(':')?;
            rhs.ends_with("= prim dummy()").then_some(var)
        })
        .collect();
    assert!(
        dummies.iter().any(|var| body.iter().any(|line| line
            .trim()
            .starts_with(&format!("release unboxed {var} Pair")))),
        "{}",
        body.join("\n")
    );
    agree_source(source);
    let host = eml_test_support::capture();
    let out = host.output();
    let program = eml_test_support::lir(source);
    let finished = eml_test_support::execute(
        &program,
        &eml_test_support::link(&program),
        &RunConfig::new(Clock::virtual_time()),
        host.into_ref(),
    );
    insta::assert_snapshot!(out.contents(), @"picked picked 3 13 6 30 .");
    insta::assert_debug_snapshot!(finished.map(|finished| finished.exit).map_err(|error| error.to_string()), @"
    Ok(
        None,
    )
    ");
}

/// `default`はフィールドを束縛しないので、行き先は値を`decref`で手放す。
#[test]
fn a_value_with_fields_that_goes_to_the_default_is_released() {
    let text = "\
layout Option { None, Some(tobj) }
entry main
fn main() -> unit {
  let s.0: obj = const \"field\"
  let d.1: tobj = con Option #1(s.0)
  switch d.1 Option { #0 -> b1, _ -> b2 }
b1:
  decref d.1
  return ()
b2:
  decref d.1
  let s.2: obj = const \"default\"
  let o.3: unit = extern std.Prelude.println(s.2)
  return o.3
}
";
    assert_eq!(
        crate::common::native::run_lir(text),
        ("default\n".to_string(), Ok(()))
    );
}

/// 同じ文字列を2つのフィールドに持つ箱を`release`で手放すと、どちらのフィールドも参照を受け取る。文字列のリテラルは
/// 不死なので、`show`で作った文字列をフィールドに入れ、解放の誤りが検査モードに見えるようにする。
#[test]
fn a_release_keeps_one_value_in_two_fields_twice() {
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry main
fn main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(7)
  dup s.0
  let d.1: obj = con (,) #0(s.0, s.0)
  unpack d.1 (,) #0(x.2: obj, y.3: obj)
  release d.1 (,) #0(x.2, y.3)
  let t.4: obj = extern core.Prelude.++(x.2, y.3)
  let o.5: unit = extern std.Prelude.println(t.4)
  return o.5
}
";
    assert_eq!(
        crate::common::native::run_lir(text),
        ("77\n".to_string(), Ok(()))
    );
}

#[test]
fn a_drop_of_a_raw_value_does_nothing() {
    let text = "\
entry main
fn main() -> unit {
  let n.0: int = extern \"core.Prelude.Num Int.+\"(1, 1)
  let u.1: unit = drop n.0
  let v.2: unit = drop #2
  return v.2
}
";
    assert_eq!(
        crate::common::native::run_lir(text),
        (String::new(), Ok(()))
    );
}

#[test]
fn an_int_variable_switch_matches_negative_and_wide_keys() {
    fn pick(n: i64) -> String {
        let text = format!(
            "\
entry main
fn main() -> unit {{
  let n.0: int = extern \"core.Prelude.Num Int.+\"({n}, 0)
  switch n.0 {{ -3 -> b1, 5000000000 -> b2, _ -> b3 }}
b1:
  let s.1: obj = const \"negative\"
  let o.2: unit = extern std.Prelude.println(s.1)
  return o.2
b2:
  let s.3: obj = const \"wide\"
  let o.4: unit = extern std.Prelude.println(s.3)
  return o.4
b3:
  let s.5: obj = const \"default\"
  let o.6: unit = extern std.Prelude.println(s.5)
  return o.6
}}
"
        );
        crate::common::native::run_lir(&text).0
    }
    assert_eq!(pick(-3), "negative\n");
    assert_eq!(pick(5_000_000_000), "wide\n");
    assert_eq!(pick(3), "default\n");
    assert_eq!(pick(5), "default\n");
}

/// 同じ箱を2回`unpack`する。`unpack`は箱を取らずにフィールドを読むので、2回目も同じフィールドを読む。
const UNPACK_TWICE: &str = "\
layout Pair { Pair(tobj, int) }
entry main
fn main() -> unit {
  let s.0: obj = const \"first\"
  let p.1: obj = con Pair #0(s.0, 2)
  unpack p.1 Pair #0(a.2: obj, n.3: int)
  dup a.2
  let o.4: unit = extern std.Prelude.println(a.2)
  unpack p.1 Pair #0(b.5: obj, m.6: int)
  release p.1 Pair #0(b.5, _)
  let o.7: unit = extern std.Prelude.println(b.5)
  return o.7
}
";

#[test]
fn an_unpack_reads_the_fields_without_taking_the_box() {
    assert_eq!(
        crate::common::native::run_lir(UNPACK_TWICE),
        ("first\nfirst\n".to_string(), Ok(()))
    );
}
