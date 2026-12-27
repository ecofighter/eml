use eml_lir::text::{read, write};
use eml_lir::{
    At, Pass, Program, Scope, Source, SourceId, passes_until, verify, verify_borrowed,
    verify_flattened, verify_scopes,
};

/// ランタイムが入る関数。テキストは`entry$main`をエントリにするので、ほかの関数は文脈のReprの引数を受けられる
/// (docs/spec/lir.mdの「verifier」)。
pub const ENTRY: &str = "entry entry$main\nfn entry$main() -> unit {\n  return ()\n}\n";

/// 名前で選んだ関数の表示。ほかの関数 (`entry$main` など) を期待値から外すため。内部の関数は `internal fn` の行から
/// 始まる。
pub fn function(shown: &str, name: &str) -> String {
    let header = shown
        .find(&format!("fn {name}("))
        .or_else(|| shown.find(&format!("fn {name:?}(")))
        .unwrap_or_else(|| panic!("no `{name}` in\n{shown}"));
    let start = shown[..header].rfind('\n').map_or(0, |newline| newline + 1);
    let end = shown[start..]
        .find("\n}\n")
        .expect("a function ends with `}`")
        + start
        + 3;
    shown[start..end].to_string()
}

/// 手で書いた LIR を box の挿入から `last` まで通した表示。構造体はまだソースから作られないので、開くパスの後の形は
/// この道で作る。表示を読み直すと同じ表示に戻り、読み直したものが `last` の後の段の verifier を通ることも確かめる。
pub fn passes_text(text: &str, last: Pass) -> String {
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    passes_until(&mut program, last);
    let shown = write(&erase_origins(&program));
    let parsed = read(&shown).unwrap_or_else(|error| panic!("{error}\n{shown}"));
    assert_eq!(
        write(&erase_origins(&parsed)),
        shown,
        "the printed LIR must read back"
    );
    let verified = match last {
        Pass::Boxing => verify_scopes(&parsed),
        Pass::Flatten => verify_flattened(&parsed),
        Pass::Contract => verify_flattened(&parsed),
        Pass::Borrow | Pass::Dispatch => verify_borrowed(&parsed),
        Pass::Perceus | Pass::Reuse => verify(&parsed),
    };
    if let Err(error) = verified {
        panic!("the LIR read back must verify: {error}\n{shown}");
    }
    shown
}

/// 出どころを消したプログラム。書き手は出どころをいつも書くので、出どころを見ないテストはこれを書く
/// (docs/implementation/testing.mdの「LIR のテキストの形」)。文と終端の出どころを`At::NONE`にし、スコープの表を
/// 既定の表にする。どちらも書き手が何も書かない形である。
pub fn erase_origins(program: &Program) -> Program {
    let mut program = program.clone();
    for function in &mut program.functions {
        for block in &mut function.blocks {
            for stmt in &mut block.stmts {
                stmt.at = At::NONE;
            }
            block.term.at = At::NONE;
        }
        let generated = Source::generated(&function.name);
        let index = match program
            .sources
            .iter()
            .position(|source| *source == generated)
        {
            Some(index) => index,
            None => {
                program.sources.push(generated);
                program.sources.len() - 1
            }
        };
        function.scopes = vec![Scope {
            source: SourceId(index as u32),
            parent: None,
        }];
    }
    program
}
