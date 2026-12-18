//! 読み込みの`App`と`Image`の表のテスト (docs/spec/native.mdの「`Image`」)。表を作る所が1つであることは、`eml_native`の
//! `image::one_producer`が走査で確かめる。
use std::collections::HashMap;

use eml_io::Clock;
use eml_jit::NativeMachine;
use eml_runtime::RunConfig;
use eml_runtime::image::DATUM_C;

use crate::common::c::{calls, dtors, linked};

const TWO_BLOCKING: &str = "\
import std.Async (Async)

extern \"C\" blocking symbol \"rs_sum_gated\" sum_gated : String -> Int -> Int -> <IO, Async> Unit
extern \"C\" blocking symbol \"rs_gate_wait\" gate_wait : Int -> <IO, Async> Int

main : Unit -> <IO, Async> Unit
main () =
  let _ = gate_wait 0
  sum_gated \"a\" 1 2
";

/// `DATUM_C`の行の`bits`は、同じ読み込みの`Image.c`の行の添字で、その行は値のslot`c:<名前>`の関数のものである。
#[test]
fn a_c_datum_names_its_row() {
    let program = eml_test_support::lir(TWO_BLOCKING);
    let host = eml_io::stdio_host(std::path::PathBuf::new());
    let mut machine = NativeMachine::new(&RunConfig::new(Clock::virtual_time()), host);
    machine
        .load(&program, &linked(&program, &calls(), &dtors()))
        .unwrap_or_else(|error| panic!("{error:?}"));
    let slots: HashMap<usize, String> = machine
        .data_symbols()
        .into_iter()
        .map(|(name, address, _)| (address.addr(), name))
        .collect();
    let image = *machine.image().expect("a program is loaded");
    // SAFETY: 表はマシンのmoduleの物で、マシンが生きている間ある
    let (data, c) = unsafe { (image.data.as_slice(), image.c.as_slice()) };
    let mut named = Vec::new();
    for row in data.iter().filter(|row| row.kind == DATUM_C) {
        // SAFETY: 名前はマシンのmoduleの塊のUTF-8の文字列である
        let name = unsafe { c[row.bits as usize].name.as_str() };
        assert_eq!(slots[&row.slot.addr()], format!("c:{name}"));
        named.push(name.to_string());
    }
    named.sort();
    assert_eq!(named, ["Main.gate_wait", "Main.sum_gated"]);
    assert_eq!(c.len(), 2);
}
