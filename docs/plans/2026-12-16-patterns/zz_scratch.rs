use crate::common::{core_text, lir_text};

const SRC: &str = "import FileIn\ndata T = | K Int FileIn.FileIn | E FileIn.FileIn\n\ng : T -> <IO> Int\ng t = match t with\n  | K n h ->\n      FileIn.close h\n      1\n  | E h ->\n      FileIn.close h\n      0\n\nf : T -> <IO> Int\nf t = match t with\n  | K n h ->\n      FileIn.close h\n      n\n  | other -> g other\n\nmain : Unit -> <IO> Unit\nmain () =\n  let r = f (E (FileIn.open \"input.txt\"))\n  println (show r)";

#[test]
fn zz_dump() {
    println!("=== CORE translate\n{}", core_text(SRC, eml_core_ir::Pass::Translate));
    println!("=== LIR boxing\n{}", lir_text(SRC, eml_lir::Pass::Boxing));
    println!("=== LIR perceus\n{}", lir_text(SRC, eml_lir::Pass::Perceus));
}
