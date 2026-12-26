//! 最適化パス。translate の出力を EP の前に書き換える (docs/spec/core-ir.md の「最適化」)。まず関数ごとの作業リストで、
//! 既知の閉包への `apply` を直接の呼び出しにし、既知の閉包を受ける関数と閉包を鍵ごとの複製にする (「既知の閉包」)。
//! 次に、本体が既知の `handle` を handler ごとの複製の呼び出しにする (「handler への特殊化」)。最後に、小さな再帰しない
//! 関数の展開と既知のコンストラクタと `con` の値の形についての複製をまとめた融合の段 (`fuse`、「融合」) を置く。段ごとに
//! `yields` の印を付け直す。最後に、直接だけ呼ばれる、値として生まれた関数を型どおりにし、到達できない関数を落とす。

mod blocks;
mod direct;
mod fuse;
mod handlers;
mod known;
mod reach;
mod specialize;
mod yields;

use crate::Program;

pub(crate) use reach::retain_reachable;
pub(crate) use yields::{recompute_yields, verify_masks};

pub fn optimize(program: &mut Program) {
    let lifted = direct::lifted(program);
    specialize::specialize(program);
    // handler への特殊化は、付け直す前の印も読む (`handlers::path`)
    let mut translated: Vec<bool> = program
        .functions
        .iter()
        .map(|function| function.yields)
        .collect();
    recompute_yields(program);
    let continued = handlers::handlers(program, &mut translated);
    recompute_yields(program);
    // `type_direct_only`は、一族のコードに残る値の参照で`split`を外すかを決め、届かない関数のコードも読む。REPLでは、
    // どの関数が届くかが入力ごとに変わる。届かない持ち主を融合しないと、融合が消すはずの`closure`が残り、同じ名前の
    // 持ち上げた関数が入力によって違うABIを持つ (docs/spec/lir.mdの「追記」)。複製の一族も同じ理由で渡す
    let families = lifted
        .iter()
        .flat_map(|&(function, root)| [function, root])
        .chain(continued.iter().flatten().copied());
    fuse::fuse(program, families);
    recompute_yields(program);
    direct::type_direct_only(program, &lifted, &continued);
    retain_reachable(program);
}
