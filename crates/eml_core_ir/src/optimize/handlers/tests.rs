use super::*;

/// 4つのhandleを持つ`main`。2つは同じブロックにあり、残りは別々のブロックにある。どのhandleも同じ本体と節を使う。
const MAIN: &str = "\
layout (,) { (,)(tobj, tobj) }
layout core.Prelude.Bool { False, True }
effect Ask { ask(unit) -> int }
entry main
fn main(p.0: unit) -> int {
  scope s0: function \"main\" @\"main.em\":5:6..16:33
  let d.1: (,){int, int} = con (,) #0(1, 1) @\"main.em\":6:11
  let c.2: tobj = closure ask(d.1) @\"main.em\":7:11
  let t.3: int = handle Ask(d.1, &body) { ask: c.2 } return &ret @\"main.em\":7:11
  let t.4: enum = extern \"core.Prelude.Eq Int.==\"(t.3, 1) @\"main.em\":9:16
  switch t.4 core.Prelude.Bool { #0 -> b1, #1 -> b2 } @\"main.em\":9:11
b1:
  jump b3(0) @\"main.em\":11:10
b2:
  let c.5: tobj = closure ask(d.1) @\"main.em\":9:26
  let t.6: int = handle Ask(d.1, &body) { ask: c.5 } return &ret @\"main.em\":9:26
  jump b3(t.6) @\"main.em\":9:26
b3(t.7: int):
  let c.8: tobj = closure ask(d.1) @\"main.em\":12:11
  let t.9: int = handle Ask(d.1, &body) { ask: c.8 } return &ret @\"main.em\":12:11
  let c.10: tobj = closure ask(d.1) @\"main.em\":14:11
  let t.11: int = handle Ask(d.1, &body) { ask: c.10 } return &ret @\"main.em\":14:11
  let t.12: int = extern \"core.Prelude.Num Int.+\"(t.3, t.7) @\"main.em\":16:20
  let t.13: int = extern \"core.Prelude.Num Int.+\"(t.12, t.9) @\"main.em\":16:24
  let t.14: int = extern \"core.Prelude.Num Int.+\"(t.13, t.11) @\"main.em\":16:28
  return t.14 @\"main.em\":16:3
}
internal yields uniform from 0 fn body(p.0: unit) -> int {
  scope s0: handle \"main\" @\"main.em\":7:18..7:24
  let t.1: int = perform Ask.ask(()) @\"main.em\":7:18
  return t.1 @\"main.em\":7:18
}
internal uniform from 1 fn ask(t.0: (,){int, int}, p.1: unit, $k.2: tobj lin, p.3: (,){int, int}) -> int {
  scope s0: clause \"Ask.ask\" \"main\" @\"main.em\":8:5..8:28
  let t.4: int = resume $k.2(1, t.0) @\"main.em\":8:22
  return t.4 @\"main.em\":8:22
}
internal uniform from 0 fn ret($r.0: int, p.1: (,){int, int}) -> int {
  scope s0: return \"main\" @\"main.em\":7:11..7:17
  return $r.0 @\"main.em\":7:11
}
";

fn main_program() -> Program {
    crate::text::read(MAIN).unwrap_or_else(|error| panic!("{error}"))
}

fn site(block: u32, stmt: usize) -> Site {
    Site {
        owner: FnIdx(0),
        block: BlockId(block),
        stmt,
    }
}

/// `Holder::of`は1度の歩きで、関数のどの地点と、`eligible`が読むどの事実も集める。
#[test]
fn a_holder_collects_every_site_and_use_of_its_function() {
    let program = main_program();
    let holder = Holder::of(&program, FnIdx(0));
    let sites: Vec<(u32, usize)> = holder
        .sites
        .iter()
        .map(|site| (site.block.0, site.stmt))
        .collect();
    assert_eq!(sites, [(0, 2), (2, 1), (3, 1), (3, 3)]);
    assert_eq!(holder.known.len(), 4);
    // 閉包はhandleで1度ずつ使い、組はどの閉包とどのhandleの`init`でも使う
    for closure in [2, 5, 8, 10] {
        assert_eq!(holder.known[&VarId(closure)].function, FnIdx(2));
        assert_eq!(holder.uses[&VarId(closure)], 1);
    }
    assert_eq!(holder.uses[&VarId(1)], 8);
    // 終端での出現も数える
    assert_eq!(holder.uses[&VarId(14)], 1);
    assert_eq!(holder.uses[&VarId(6)], 1);
}

/// 地点を一度にまとめて替えた関数は、地点を後ろから1つずつつなぎ、handlerごとにすべてのブロックから閉包を
/// 消した関数と同じになる。代わりの文の中の、消す閉包の文も消える。
#[test]
fn replacing_every_site_at_once_matches_one_splice_per_site() {
    let program = main_program();
    let main = program.function(FnIdx(0));
    let at = main.blocks[0].stmts[0].at;
    // 地点ごとに、組の文と、その地点の閉包の文の写しの2つを代わりの文にする
    let cases: Vec<(Site, Vec<VarId>)> = vec![
        (site(0, 2), vec![VarId(2)]),
        (site(2, 1), vec![VarId(5)]),
        (site(3, 1), vec![VarId(8)]),
        (site(3, 3), vec![VarId(10)]),
    ];
    let replacement = |site: Site| -> Vec<Stmt> {
        let closure = main.blocks[site.block.0 as usize].stmts[site.stmt - 1].clone();
        vec![Stmt::new(at, main.blocks[0].stmts[0].kind.clone()), closure]
    };

    let mut expected = main.clone();
    for (site, _) in cases.iter().rev() {
        expected.blocks[site.block.0 as usize]
            .stmts
            .splice(site.stmt..=site.stmt, replacement(*site));
    }
    for (_, closures) in &cases {
        for block in &mut expected.blocks {
            block.stmts.retain(|stmt| {
                !matches!(&stmt.kind, StmtKind::Let {
                    var,
                    rhs: Rhs::MakeClosure(..),
                } if closures.contains(var))
            });
        }
    }

    let mut rewrites: Vec<Rewritten> = cases
        .iter()
        .map(|(site, closures)| Rewritten {
            site: *site,
            stmts: replacement(*site),
            closures,
        })
        .collect();
    let mut actual = main.clone();
    replace_sites(&mut actual, &mut rewrites);
    assert_eq!(actual, expected);
    // どの閉包の文も消え、地点ごとに組の文が1つ残る
    let lengths: Vec<usize> = actual
        .blocks
        .iter()
        .map(|block| block.stmts.len())
        .collect();
    assert_eq!(lengths, [3, 0, 1, 5]);
}
