//! 特殊化が1つの所に書くコードの上限。特殊化が1つの所に書くのは、多くとも、展開してよい関数の本体1つ分である
//! (docs/spec/core-ir.mdの「特殊化の上限」)。関数の本体を写してよいかは`small`で、値の並びを開いてよいかは`listable`で
//! 決める。融合の展開は、スコープの鎖の深さ (`shallow`)も見る。

use crate::{CoreFn, Rhs, StmtKind, TermKind};

/// 大きさ (`size`) を数えるとき、1つの文か終端をいくつの要素と数えるか。4にしたのは、文と終端を合わせて10から40個持つ
/// 関数の99%で、その1つあたりの要素が3.5個以下だからである。ふつうの関数の大きさは文の数で決まり、幅の広い文を持つ
/// 関数の大きさだけが要素の数で決まる (docs/implementation/benchmarks.mdの「`INLINE_LIMIT`と`GROWTH_FACTOR`」)。
const STEP_SIZE: usize = 4;

/// 1つの所に書く大きさの上限。文と終端なら40個分である。40にした理由はdocs/implementation/benchmarks.mdの
/// 「`INLINE_LIMIT`と`GROWTH_FACTOR`」にある。
pub(crate) const INLINE_LIMIT: usize = 40 * STEP_SIZE;

/// 融合が展開してよい本体のスコープの表の、最も深い展開の鎖の長さの予算。鎖がこの値より浅い本体だけを展開する。展開する
/// たびに本体の文と終端が届くスコープを呼ぶ側の表に継ぐので、呼び出しの鎖`f{i} x = f{i-1} x`を全部展開すると、
/// `f{i}`がi段の鎖を持ち、表の大きさの和が鎖の長さの2乗になるためである。予算があれば、1回の展開で継ぐスコープは
/// 本体の文と終端の数のこの値倍までになる。深さは本体の表だけで決まるので、名前が同じ関数のコードは変わらない
/// (docs/spec/core-ir.mdの「融合が止まること」)。
const MAX_INLINE_DEPTH: usize = 32;

/// `function`の本体のスコープの鎖が`MAX_INLINE_DEPTH`より浅いか。
pub(crate) fn shallow(function: &CoreFn) -> bool {
    eml_lir::origins::depth(&function.scopes) < MAX_INLINE_DEPTH
}

/// `function`の本体の大きさが上限以下か。
pub(crate) fn small(function: &CoreFn) -> bool {
    size(function) <= INLINE_LIMIT
}

/// `count`個の値を、1つの所に並べて書いてよいか。
pub(crate) fn listable(count: usize) -> bool {
    count <= INLINE_LIMIT
}

/// 関数の大きさ。文の数の`STEP_SIZE`倍と、要素の数の大きい方である。ブロックの終端も1つの文と数える。文を
/// 持たないブロックが多い関数 (定数を返す枝の多い`match`)も、展開すれば終端の数だけコードが増えるためである。要素も
/// 数えるのは、n個のフィールドの`con`や`unpack`も、展開すればnに比例してコードを増やすためである。丸めないので、展開した
/// 関数の大きさは、元の大きさと本体の大きさの和を超えない
/// (docs/spec/core-ir.mdの「インライン化」)。
pub(crate) fn size(function: &CoreFn) -> usize {
    let mut steps = 0;
    let mut elements = 0;
    for block in &function.blocks {
        steps += block.stmts.len() + 1;
        for stmt in &block.stmts {
            stmt.kind.for_each_atom(|_| elements += 1);
            elements += match &stmt.kind {
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Call { call: _, mask },
                } => mask.len(),
                StmtKind::Let { var: _, rhs: _ } => 0,
                StmtKind::Unpack {
                    value: _,
                    ctor: _,
                    fields,
                } => fields.vars().len(),
            };
        }
        block.term.kind.for_each_atom(|_| elements += 1);
        if let TermKind::Switch {
            scrutinee: _,
            layout: _,
            cases,
            default: _,
        } = &block.term.kind
        {
            elements += cases.iter().map(|case| case.fields.len()).sum::<usize>();
        }
    }
    (STEP_SIZE * steps).max(elements)
}
