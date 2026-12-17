//! `Std.Heap`の型の規則 (docs/spec/stdlib.mdの「`Std.Heap`」)。

use crate::common::{check_short, kinds};

/// ハンドルの型 (`Chan a`) の型引数は、番地の型の規則のあとも`Unr`に縛られない
/// (docs/spec/declarations.mdの「`extern`」)。
#[test]
fn handle_types_still_hold_linear_values() {
    let text = "\
import Chan
import FileIn

f : Chan.Chan FileIn.FileIn -> <IO> Unit
f c = Chan.close c

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// 番地の型 (`Ref h a`) を読む行は、`a`を`Unr`に縛る。包みの関数のスキームにその制約が残る。`h`も縛るが、`h`は値を
/// 持たないので害はない。
#[test]
fn address_rows_fix_the_value_to_unr() {
    let text = "\
import Heap

read : Heap.Ref h a -> <Heap.Heap h> a
read r = Heap.get r

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
    insta::assert_snapshot!(kinds(text, "read"), @"  kinds: h <= Unr, a <= Unr");
}
