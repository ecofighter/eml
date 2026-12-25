//! 段2: SCC ごとに Kind の問題をまとめて解き、違反を集め、各宣言のスキームに残す制約を求める
//! (docs/spec/types.md の「推論」)。推論の表は使わず、番号の上の束だけを扱う。

use std::cell::RefCell;

use eml_hir::ValueItem;
use rustc_hash::{FxHashMap, FxHashSet};

use super::problem::{Bounds, KindProblem, KindScheme, OwnVars};
use super::{Bound, CarriedInner, Carry, KindOrigin, KindReason, KindVar, Level, Provenance, Span};
use crate::ty::{Linearity, Multiplicity};

/// 1つの SCC を解いた結果。`schemes` は `members` と同じ順に並ぶ。
pub(crate) struct Solution {
    pub schemes: Vec<KindScheme>,
    /// 違反のうち `reportable` が報告すると決めたものの由来。由来を付け忘れた違反は、release ビルドでは
    /// `unattributed_origin` の由来で入る。並べ替えと重複除去は、呼ぶ側がプログラム全体でまとめて行う。
    pub violated: Vec<KindOrigin>,
    /// 本体の型を書き出すときに、本体の変数の値を求めるための線形性の解。
    pub lin: LinSolution,
}

/// SCC の線形性の解のうち、本体の型の書き出しが読むもの
/// (docs/spec/types.md の「書き出すときの規則」)。
pub(crate) struct LinSolution {
    /// 合わせた制約のグラフ。成分と下向きの辺を、書き出す変数の要約に使う。
    pub(super) graph: Graph<Linearity>,
    /// 最小解。合わせた番号で引く。
    pub(super) values: Vec<Linearity>,
    /// メンバーごとの、表の Kind 変数の番号から合わせた番号へのずれ。
    pub(super) offsets: Vec<usize>,
}

/// `members` は1つの SCC の宣言とその問題、`schemes` は前の SCC と本体のない宣言のスキームである。
pub(crate) fn solve_scc(
    members: &[(ValueItem, &KindProblem)],
    schemes: &FxHashMap<ValueItem, KindScheme>,
) -> Solution {
    let merged = merge(members, schemes);
    let (lin, lin_violated, lin_causes) = solve_with_causes(&merged.lin);
    let (mult, mult_violated) = solve(&merged.mult);
    // 多重度の制約には定数の上限がないので、多重度の束だけでは破れる制約がない。多重度を読むのは持ち越しの制約だけである
    // (docs/spec/types.mdの「推論」)。
    debug_assert!(mult_violated.is_empty());
    let lin_graph = Graph::new(
        &merged.lin,
        merged.own.iter().map(|own| own.lin.clone()).collect(),
    );
    let mult_graph = Graph::new(
        &merged.mult,
        merged.own.iter().map(|own| own.mult.clone()).collect(),
    );
    let carry_violated = violated_carries(&merged.carries, &lin, &mult);
    let (lin_bounds, causes) = (&merged.lin, &lin_causes);
    let lin_reported = lin_violated.iter().flat_map(|&index| {
        reportable(&lin_bounds.origins[index])
            .into_iter()
            .map(move |origin| with_cause(origin, lin_bounds, index, causes))
    });
    let violated = lin_reported
        .chain(
            carry_violated
                .iter()
                .flat_map(|&index| reportable(&merged.carries[index].origin)),
        )
        .collect();
    let distinct = distinct_carries(&merged.carries, &lin_graph, &mult_graph);
    let mut carries = CarryPairs::new(&distinct, &lin_graph, &mult_graph);
    let schemes = (0..merged.own.len())
        .map(|member| KindScheme {
            lin: residual(&lin_graph, member),
            mult: residual(&mult_graph, member),
            carries: carries.of(&lin_graph, &mult_graph, member),
            aux_lin: 0,
        })
        .collect();
    Solution {
        schemes,
        violated,
        lin: LinSolution {
            graph: lin_graph,
            values: lin,
            offsets: merged.lin_offsets,
        },
    }
}

/// 違反した制約のうち報告するものの由来。射影の制約は、その要素かフィールドを捨てる射影ごとの由来に展開する。
/// 由来を付け忘れた制約の違反は処理系の誤りである。debugビルドでは止め、releaseビルドでは、違反のあるプログラムを
/// 通さないよう関数を指すE3001にする。
fn reportable(provenance: &Provenance) -> Vec<KindOrigin> {
    match provenance {
        Provenance::At(origin) => vec![KindOrigin::clone(origin)],
        Provenance::Discards(sites, element) => sites.origins(*element).collect(),
        Provenance::Suppressed | Provenance::Given => Vec::new(),
        Provenance::Declaration | Provenance::Join => {
            unreachable!("a constraint from a declaration or a join alone is never violated")
        }
        Provenance::Unattributed(span) => {
            debug_assert!(false, "a violated Kind constraint has no origin");
            vec![unattributed_origin(*span)]
        }
    }
}

/// 操作の型が節に求める制約の違反に、下限を作ったラムダの位置を足す。制約は操作の型から出るので、由来だけでは
/// 線形な値がどこから来たかを指せないためである (docs/implementation/diagnostics.md の「線形性の診断」)。
fn with_cause<T: Level>(
    mut origin: KindOrigin,
    bounds: &Bounds<T>,
    violated: usize,
    causes: &[Option<usize>],
) -> KindOrigin {
    let KindReason::OperationType { lambda, .. } = &mut origin.reason else {
        return origin;
    };
    let (Bound::Var(lower), _) = bounds.constraints[violated] else {
        return origin;
    };
    if let Some(cause) = causes[lower.index()]
        && let Provenance::At(found) = &bounds.origins[cause]
        && found.reason == KindReason::CapturedByLambda
        && found.span.file == origin.span.file
    {
        *lambda = Some(found.span.range);
    }
    origin
}

/// 由来を付け忘れた違反を、release ビルドで報告するときの由来。
fn unattributed_origin(span: Span) -> KindOrigin {
    KindOrigin {
        span,
        reason: KindReason::Unified,
    }
}

/// SCC の問題を1つの番号の空間に並べ、Kind の具体化の記録を展開したもの。
struct Merged {
    lin: Bounds<Linearity>,
    mult: Bounds<Multiplicity>,
    carries: Vec<Carry>,
    /// 各宣言の自分の Kind 変数。まとめた後の番号である。
    own: Vec<OwnVars>,
    /// 各宣言の線形性の変数の番号のずれ。
    lin_offsets: Vec<usize>,
}

fn merge(
    members: &[(ValueItem, &KindProblem)],
    schemes: &FxHashMap<ValueItem, KindScheme>,
) -> Merged {
    let mut offsets = Vec::new();
    let (mut lin_vars, mut mult_vars) = (0, 0);
    for (_, problem) in members {
        offsets.push((lin_vars, mult_vars));
        lin_vars += problem.lin.vars;
        mult_vars += problem.mult.vars;
    }
    let position: FxHashMap<ValueItem, usize> = members
        .iter()
        .enumerate()
        .map(|(index, (decl, _))| (*decl, index))
        .collect();
    let own = members
        .iter()
        .zip(&offsets)
        .map(|((_, problem), &(l, m))| OwnVars {
            lin: problem.own.lin.iter().map(|&v| shift_var(v, l)).collect(),
            mult: problem.own.mult.iter().map(|&v| shift_var(v, m)).collect(),
        })
        .collect();
    let mut merged = Merged {
        lin: Bounds {
            vars: lin_vars,
            ..Bounds::default()
        },
        mult: Bounds {
            vars: mult_vars,
            ..Bounds::default()
        },
        carries: Vec::new(),
        own,
        lin_offsets: offsets.iter().map(|&(l, _)| l).collect(),
    };
    for ((_, problem), &(l, m)) in members.iter().zip(&offsets) {
        merged.copy_own(problem, (l, m));
        for instance in &problem.instances {
            let lin: Vec<KindVar> = instance.lin.iter().map(|&v| shift_var(v, l)).collect();
            let mult: Vec<KindVar> = instance.mult.iter().map(|&v| shift_var(v, m)).collect();
            match position.get(&instance.decl) {
                Some(&callee) => merged.equate(&lin, &mult, callee),
                None => {
                    let scheme = schemes
                        .get(&instance.decl)
                        .expect("a callee is solved before its callers");
                    merged.copy_scheme(scheme, &lin, &mult, &instance.origin);
                }
            }
        }
    }
    merged
}

impl Merged {
    /// 宣言の自分の制約を、番号をずらして足す。
    fn copy_own(&mut self, problem: &KindProblem, (l, m): (usize, usize)) {
        for (&(lower, upper), origin) in problem.lin.constraints.iter().zip(&problem.lin.origins) {
            self.lin
                .require(shift(lower, l), shift(upper, l), origin.clone());
        }
        for (&(lower, upper), origin) in problem.mult.constraints.iter().zip(&problem.mult.origins)
        {
            self.mult
                .require(shift(lower, m), shift(upper, m), origin.clone());
        }
        for carry in &problem.carries {
            self.carries.push(Carry {
                lin: shift(carry.lin, l),
                mult: shift(carry.mult, m),
                origin: carry.origin.clone(),
            });
        }
    }

    /// 同じSCCの宣言の参照は、多相化する前のKind変数を共有するのと同じ解にする (docs/spec/types.mdの「推論」)。
    /// 変数どうしの制約は違反にならないので、宣言の由来にする。
    fn equate(&mut self, lin: &[KindVar], mult: &[KindVar], callee: usize) {
        debug_assert_eq!(lin.len(), self.own[callee].lin.len());
        debug_assert_eq!(mult.len(), self.own[callee].mult.len());
        for (&v, &w) in lin.iter().zip(&self.own[callee].lin) {
            self.lin
                .require(Bound::Var(v), Bound::Var(w), Provenance::Declaration);
            self.lin
                .require(Bound::Var(w), Bound::Var(v), Provenance::Declaration);
        }
        for (&v, &w) in mult.iter().zip(&self.own[callee].mult) {
            self.mult
                .require(Bound::Var(v), Bound::Var(w), Provenance::Declaration);
            self.mult
                .require(Bound::Var(w), Bound::Var(v), Provenance::Declaration);
        }
    }

    /// 前の SCC の宣言のスキームを、具体化した変数について足す。参照した位置の由来 (`Passed`) は、呼んだ関数の中の
    /// 持ち越しを指す `CarriedThrough` にする。呼んだ側の違反が、呼んだ関数の中の呼び出しを指せるようにするため
    /// (docs/implementation/diagnostics.md の E3006)。
    fn copy_scheme(
        &mut self,
        scheme: &KindScheme,
        lin: &[KindVar],
        mult: &[KindVar],
        origin: &Provenance,
    ) {
        // 補助の変数はどの型にも現れないので、具体化の記録は持たない。写しどうしが値を共有しないよう、写すたびに
        // 新しい変数にする(docs/spec/types.mdの「推論」)
        let aux: Vec<KindVar> = (0..scheme.aux_lin).map(|_| self.lin.fresh()).collect();
        let rename_lin = |bound: Bound<Linearity>| match bound {
            Bound::Var(v) if v.index() < lin.len() => Bound::Var(lin[v.index()]),
            Bound::Var(v) => {
                // 具体化した変数が宣言自身の変数より少ないと、自分の変数を補助の変数に取り違える。最後の補助の変数は
                // joinの制約にいつも現れるので、そのときは番号がここで表を超える
                debug_assert!(
                    v.index() < lin.len() + aux.len(),
                    "scheme variable {} lies past {} instantiated and {} auxiliary variables",
                    v.index(),
                    lin.len(),
                    aux.len()
                );
                Bound::Var(aux[v.index() - lin.len()])
            }
            constant => constant,
        };
        let rename_mult = |bound: Bound<Multiplicity>| match bound {
            Bound::Var(v) => Bound::Var(mult[v.index()]),
            constant => constant,
        };
        for &(lower, upper) in &scheme.lin {
            self.lin
                .require(rename_lin(lower), rename_lin(upper), origin.clone());
        }
        for &(lower, upper) in &scheme.mult {
            self.mult
                .require(rename_mult(lower), rename_mult(upper), origin.clone());
        }
        for carry in &scheme.carries {
            let origin = match origin {
                Provenance::At(at) if let KindReason::Passed(name) = &at.reason => {
                    Provenance::at(KindOrigin {
                        span: at.span,
                        reason: KindReason::CarriedThrough {
                            name: name.clone(),
                            inner: carry.origin.origin().map(CarriedInner::of),
                        },
                    })
                }
                other => other.clone(),
            };
            self.carries.push(Carry {
                lin: rename_lin(carry.lin),
                mult: rename_mult(carry.mult),
                origin,
            });
        }
    }
}

fn shift_var(var: KindVar, offset: usize) -> KindVar {
    KindVar::from_index(var.index() + offset)
}

fn shift<T>(bound: Bound<T>, offset: usize) -> Bound<T> {
    match bound {
        Bound::Var(v) => Bound::Var(shift_var(v, offset)),
        constant => constant,
    }
}

/// 最小解と、満たせなかった制約 (定数の上限を超えたもの) の番号。上がった変数をワークリストに入れ、上向きの辺に沿って
/// 伝える。束の高さが小さいので、各変数が上がる回数は高々その高さで、時間は制約の数に比例する。
pub(crate) fn solve<T: Level>(bounds: &Bounds<T>) -> (Vec<T>, Vec<usize>) {
    let (values, violated, _) = solve_with_causes(bounds);
    (values, violated)
}

/// `solve` に加えて、変数ごとに、その値を作った制約の番号を返す。ふつうは定数の下限の制約である。原因がjoinの制約
/// (`Provenance::Join`)なら、値をjoinの外へ伝えた最初のjoinでない制約を原因にする。
fn solve_with_causes<T: Level>(bounds: &Bounds<T>) -> (Vec<T>, Vec<usize>, Vec<Option<usize>>) {
    let mut values = vec![T::BOTTOM; bounds.vars];
    let mut causes: Vec<Option<usize>> = vec![None; bounds.vars];
    let mut upward: Vec<Vec<(usize, usize)>> = vec![Vec::new(); bounds.vars];
    let mut work = Vec::new();
    let join = |index: usize| bounds.origins[index] == Provenance::Join;
    for (index, &(lower, upper)) in bounds.constraints.iter().enumerate() {
        match (lower, upper) {
            (Bound::Var(a), Bound::Var(b)) => upward[a.index()].push((b.index(), index)),
            (Bound::Const(c), Bound::Var(b)) if c > values[b.index()] => {
                values[b.index()] = c;
                causes[b.index()] = Some(index);
                work.push(b.index());
            }
            _ => {}
        }
    }
    while let Some(v) = work.pop() {
        for &(w, edge) in &upward[v] {
            if values[v] > values[w] {
                values[w] = values[v];
                causes[w] = match causes[v] {
                    Some(cause) if join(cause) && !join(edge) => Some(edge),
                    cause => cause,
                };
                work.push(w);
            }
        }
    }
    let value = |bound: Bound<T>| match bound {
        Bound::Const(c) => c,
        Bound::Var(v) => values[v.index()],
    };
    let violated = bounds
        .constraints
        .iter()
        .enumerate()
        .filter(|(_, (lower, upper))| matches!(upper, Bound::Const(c) if value(*lower) > *c))
        .map(|(index, _)| index)
        .collect();
    (values, violated, causes)
}

/// 破れた持ち越しの制約の番号。持ち越しの制約はどちらの束の最小解も動かさないので、解いた後に確かめればよい。
pub(crate) fn violated_carries(
    carries: &[Carry],
    lin: &[Linearity],
    mult: &[Multiplicity],
) -> Vec<usize> {
    let lin_value = |bound: Bound<Linearity>| match bound {
        Bound::Const(c) => c,
        Bound::Var(v) => lin[v.index()],
    };
    let mult_value = |bound: Bound<Multiplicity>| match bound {
        Bound::Const(c) => c,
        Bound::Var(v) => mult[v.index()],
    };
    carries
        .iter()
        .enumerate()
        .filter(|(_, carry)| {
            lin_value(carry.lin) == Linearity::Lin && mult_value(carry.mult) == Multiplicity::Multi
        })
        .map(|(index, _)| index)
        .collect()
}

/// 変数どうしの制約のグラフを強連結成分に縮めたもの。残す制約は成分の DAG の上で求める。同じ循環に入った変数は等しいので、
/// 関数ごとに循環を1周せずに済む。
pub(super) struct Graph<T> {
    /// 変数ごとの成分の番号。
    pub component: Vec<usize>,
    /// 成分の変数に付いた定数の上限の最小と、定数の下限の最大。
    upper: Vec<Option<T>>,
    lower: Vec<Option<T>>,
    /// SCC の宣言ごとの自分の変数 (`Shape` の番号の順)。
    own: Vec<Vec<KindVar>>,
    /// 上向き (下限から上限へ) と下向きの辺。
    #[cfg_attr(
        not(debug_assertions),
        allow(
            dead_code,
            reason = "`residual`の答えを確かめる古い歩きと、その単体テストだけが読む"
        )
    )]
    upward: Edges,
    pub downward: Edges,
    /// `reach` が上向きと下向きにたどるときの近道。
    #[cfg_attr(
        not(debug_assertions),
        allow(
            dead_code,
            reason = "`residual`の答えを確かめる古い歩きと、その単体テストだけが読む"
        )
    )]
    upward_shortcut: Shortcut<T>,
    #[cfg_attr(
        not(debug_assertions),
        allow(
            dead_code,
            reason = "`residual`の答えを確かめる古い歩きと、その単体テストだけが読む"
        )
    )]
    downward_shortcut: Shortcut<T>,
    /// `residual`が引く、成分ごとの定数のまとめ。
    closure: Closure<T>,
    /// `residual`がメンバーごとに使い回す印。メンバーごとに作り直すと、メンバーの数と成分の数の積の時間がかかる。
    marks: RefCell<Marks>,
}

/// 成分ごとの、その向きにたどって届く定数のまとめ。グラフごとに1回、成分の番号の順に求める。
struct Closure<T> {
    /// 成分自身とその上のすべての成分の定数の上限の最小。
    up: Vec<Option<T>>,
    /// 成分自身とその下のすべての成分の定数の下限の最大。
    down: Vec<Option<T>>,
    /// 成分ごとの、上の隣の`up`の値を水準ごとに数えたもの。成分ごとに`T::ALL`の順で`T::ALL.len()`個ずつ並ぶ。
    up_counts: Vec<u32>,
    /// 下の隣の`down`の値を同じく数えたもの。
    down_counts: Vec<u32>,
}

impl<T: Level> Closure<T> {
    fn new(
        upward: &[Vec<usize>],
        downward: &[Vec<usize>],
        upper: &[Option<T>],
        lower: &[Option<T>],
    ) -> Closure<T> {
        let count = upper.len();
        let levels = T::ALL.len();
        // 上の隣は番号が小さく、下の隣は番号が大きいので、隣の値を先に決める順に見る
        let mut up = upper.to_vec();
        for component in 0..count {
            for &next in &upward[component] {
                debug_assert!(next < component, "an upward neighbour has a smaller number");
                up[component] = pick(up[component], up[next], true);
            }
        }
        let mut down = lower.to_vec();
        for component in (0..count).rev() {
            for &next in &downward[component] {
                debug_assert!(next > component, "a downward neighbour has a larger number");
                down[component] = pick(down[component], down[next], false);
            }
        }
        let counts = |edges: &[Vec<usize>], values: &[Option<T>]| {
            let mut out = vec![0; count * levels];
            for (component, list) in edges.iter().enumerate() {
                for value in list.iter().filter_map(|&next| values[next]) {
                    out[component * levels + value.rank()] += 1;
                }
            }
            out
        };
        let up_counts = counts(upward, &up);
        let down_counts = counts(downward, &down);
        Closure {
            up,
            down,
            up_counts,
            down_counts,
        }
    }
}

/// 2つの定数をまとめる。`up`なら上限なので最小を、そうでなければ下限なので最大を取る。
fn pick<T: Level>(a: Option<T>, b: Option<T>, up: bool) -> Option<T> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if up { a.min(b) } else { a.max(b) }),
        (a, b) => a.or(b),
    }
}

/// `residual`の1つのメンバーの印。どの印も世代の数えで、数えが今の世代と等しい成分に印がある。メンバーや歩きごとに
/// 世代を1つ進めるので、印を消す時間はかからない。
struct Marks {
    /// `below`と`between`の世代。メンバーごとに進める。
    member: u32,
    /// `seen`の世代。歩きごとに進める。
    walk: u32,
    /// 残す成分の下で、番号が残す成分の番号の最大以下の成分。
    below: Vec<u32>,
    /// `below`のうち、残す成分から`up_in`に沿って上へ届く成分。2つの残す成分の間にある成分と、残す成分自身である。
    between: Vec<u32>,
    /// 1回の歩きで訪ねた成分。
    seen: Vec<u32>,
    /// `below`の成分の間で、`below`を求める歩きがたどった辺。`up_in[c]`は`c`の上の隣、`down_in[c]`は下の隣である。
    up_in: Vec<Vec<usize>>,
    down_in: Vec<Vec<usize>>,
    /// `up_in`と`down_in`に書いた成分。次のメンバーの前に空にする。
    touched: Vec<usize>,
}

/// 世代を1つ進める。数えが一周したら印をすべて消してから使う。
fn next_generation(generation: &mut u32, marks: &mut [&mut Vec<u32>]) {
    if *generation == u32::MAX {
        for mark in marks.iter_mut() {
            mark.fill(0);
        }
        *generation = 0;
    }
    *generation += 1;
}

impl Marks {
    fn new(count: usize) -> Marks {
        Marks {
            member: 0,
            walk: 0,
            below: vec![0; count],
            between: vec![0; count],
            seen: vec![0; count],
            up_in: vec![Vec::new(); count],
            down_in: vec![Vec::new(); count],
            touched: Vec::new(),
        }
    }

    /// 残す成分`kept`について`below`と`between`に印を付ける。残す成分から別の残す成分へ上向きに行く道は、
    /// 行き先の成分の下で、番号が出発した成分の番号以下の成分だけを通る。だから`below`は、そういう道をどれも含む。
    fn mark<T>(&mut self, graph: &Graph<T>, kept: &FxHashMap<usize, Vec<usize>>) {
        for &component in &self.touched {
            self.up_in[component].clear();
            self.down_in[component].clear();
        }
        self.touched.clear();
        next_generation(&mut self.member, &mut [&mut self.below, &mut self.between]);
        let generation = self.member;
        #[expect(
            clippy::disallowed_methods,
            reason = "印を付ける順は、印の付いた集合にも、`up_in`と`down_in`が持つ辺の集合にも届かない"
        )]
        let starts: Vec<usize> = kept.keys().copied().collect();
        let last = starts.iter().copied().max().unwrap_or(0);
        for &component in &starts {
            self.below[component] = generation;
            self.touched.push(component);
        }
        let mut work = starts.clone();
        while let Some(component) = work.pop() {
            // 下の隣は番号の順に並ぶので、`last`を超えた所から先は見ない
            for &next in &graph.downward.all[component] {
                if next > last {
                    break;
                }
                self.down_in[component].push(next);
                self.up_in[next].push(component);
                if self.below[next] != generation {
                    self.below[next] = generation;
                    self.touched.push(next);
                    work.push(next);
                }
            }
        }
        for &component in &starts {
            self.between[component] = generation;
        }
        let mut work = starts;
        while let Some(component) = work.pop() {
            for &next in &self.up_in[component] {
                if self.between[next] != generation {
                    self.between[next] = generation;
                    work.push(next);
                }
            }
        }
    }

    /// `start`の残す成分から`up`の向きに、残す成分に入らずに歩く。返すものは`Graph::reach`と同じで、出会った残す
    /// 成分と、通った成分の定数のまとめである。印のある隣だけに入る。印のない隣の先には残す成分がないので、
    /// その先の定数は`Closure`のまとめから取る。訪ねた成分ごとの量は印のある隣の数と水準の数で済む。
    fn walk<T: Level>(
        &mut self,
        graph: &Graph<T>,
        kept: &FxHashMap<usize, Vec<usize>>,
        start: usize,
        up: bool,
    ) -> (Vec<usize>, Option<T>) {
        next_generation(&mut self.walk, &mut [&mut self.seen]);
        let (generation, walk) = (self.member, self.walk);
        let closure = &graph.closure;
        let (bounds, values, counts, neighbours) = if up {
            (&graph.upper, &closure.up, &closure.up_counts, &self.up_in)
        } else {
            (
                &graph.lower,
                &closure.down,
                &closure.down_counts,
                &self.down_in,
            )
        };
        let levels = T::ALL.len();
        let mut left = vec![0; levels];
        let mut found = Vec::new();
        let mut constant = None;
        self.seen[start] = walk;
        let mut work = vec![start];
        while let Some(component) = work.pop() {
            constant = pick(constant, bounds[component], up);
            left.copy_from_slice(&counts[component * levels..(component + 1) * levels]);
            for &next in &neighbours[component] {
                if self.between[next] != generation {
                    continue;
                }
                if let Some(value) = values[next] {
                    left[value.rank()] -= 1;
                }
                if self.seen[next] == walk {
                    continue;
                }
                self.seen[next] = walk;
                if kept.contains_key(&next) {
                    found.push(next);
                } else {
                    work.push(next);
                }
            }
            // 残った数えは印のない隣の値である。上限なら最も小さい水準、下限なら最も大きい水準を取る
            let mut ranks = (0..levels).filter(|&rank| left[rank] > 0);
            let beyond = if up { ranks.next() } else { ranks.next_back() };
            constant = pick(constant, beyond.map(|rank| T::ALL[rank]), up);
        }
        (found, constant)
    }
}

/// `reach`が1つの向きにたどるとき、入らずに済む隣を前もって分けておくための情報。
///
/// その向きにたどった先 (成分自身を含む) に宣言の変数を含む成分がない成分を「閉じた成分」と呼ぶ。閉じた成分からは
/// 残す成分に届かないので、`reach`がそこから見つけるのは、届く成分の定数をまとめた値だけである。`Unr`の上限を
/// 持つ型変数がある関数をSCCの各メンバーが呼ぶと、メンバーの変数の成分から、上限を持つ参照の成分へメンバーの数だけ
/// 辺が出る。その辺を宣言ごとにたどると2乗の時間になるので、閉じた隣の値は先にまとめておく。
///
/// その向きにたどった先に定数がなく、届く宣言の変数がどれも1つの宣言のものである成分を「1つの宣言だけの成分」と
/// 呼ぶ。1つの宣言だけの成分はほかの宣言の残す制約に何も足さないので、`reach`はその宣言のときだけそこへ入る。たとえば
/// 循環するSCCでは、全メンバーが共有する成分と1つのメンバーの矢印のKind変数の間に、joinの変数(`Provenance::Join`)が
/// 入ることがある。そのjoinの変数をメンバーごとにすべてたどると、2乗の時間がかかる。
#[cfg_attr(
    not(debug_assertions),
    allow(
        dead_code,
        reason = "`residual`の答えを確かめる古い歩きと、その単体テストだけが読む"
    )
)]
struct Shortcut<T> {
    /// 成分ごとの、何もない成分でも、閉じた成分でも、1つの宣言だけの成分でもない隣。
    open: Vec<Vec<usize>>,
    /// 成分ごとの、1つの宣言だけの成分である隣を、その宣言の番号と組にして宣言の順に並べたもの。
    private: Vec<Vec<(usize, usize)>>,
    /// 成分ごとの、閉じた隣から届く成分の定数をまとめた値。上向きなら上限の最小、下向きなら下限の最大である。
    beyond: Vec<Option<T>>,
}

/// 成分から1つの向きにたどった先に、どの宣言の変数があるか。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owners {
    Nobody,
    Only(usize),
    Many,
}

impl Owners {
    fn and(self, other: Owners) -> Owners {
        match (self, other) {
            (Owners::Nobody, x) | (x, Owners::Nobody) => x,
            (Owners::Only(a), Owners::Only(b)) if a == b => self,
            _ => Owners::Many,
        }
    }
}

impl<T: Level> Shortcut<T> {
    /// `pick`は2つの定数をまとめる。
    fn new(
        edges: &Edges,
        bounds: &[Option<T>],
        owners: &[usize],
        last_owner: &[Option<usize>],
        descending: bool,
        pick: impl Fn(T, T) -> T,
    ) -> Shortcut<T> {
        let count = edges.all.len();
        let join = |a: Option<T>, b: Option<T>| match (a, b) {
            (Some(a), Some(b)) => Some(pick(a, b)),
            (a, b) => a.or(b),
        };
        // 隣の成分を先に決めるため、隣の番号の側から順に見る (`Edges::new` と同じ順)
        let order: Vec<usize> = if descending {
            (0..count).rev().collect()
        } else {
            (0..count).collect()
        };
        let mut owned_by = vec![Owners::Nobody; count];
        let mut reached = bounds.to_vec();
        for component in order {
            let mut acc = match owners[component] {
                0 => Owners::Nobody,
                1 => Owners::Only(last_owner[component].expect("one owner")),
                _ => Owners::Many,
            };
            for &next in &edges.all[component] {
                acc = acc.and(owned_by[next]);
                reached[component] = join(reached[component], reached[next]);
            }
            owned_by[component] = acc;
        }
        let closed = |next: usize| owned_by[next] == Owners::Nobody;
        let private_of = |next: usize| match owned_by[next] {
            Owners::Only(member) if reached[next].is_none() => Some(member),
            _ => None,
        };
        let open = edges
            .active
            .iter()
            .map(|list| {
                list.iter()
                    .copied()
                    .filter(|&next| !closed(next) && private_of(next).is_none())
                    .collect()
            })
            .collect();
        let private = edges
            .active
            .iter()
            .map(|list| {
                let mut out: Vec<(usize, usize)> = list
                    .iter()
                    .filter_map(|&next| private_of(next).map(|m| (m, next)))
                    .collect();
                out.sort_unstable();
                out
            })
            .collect();
        let beyond = edges
            .active
            .iter()
            .map(|list| {
                list.iter()
                    .filter(|&&next| closed(next))
                    .fold(None, |acc, &next| join(acc, reached[next]))
            })
            .collect();
        Shortcut {
            open,
            private,
            beyond,
        }
    }
}

/// 1つの向きの辺と、たどるときに入る意味のない隣を見分けるための情報。
///
/// その向きにたどった先 (成分自身を含む) に定数がなく、成分自身のほかにどの宣言の変数を含む成分もない成分を
/// 「何もない成分」と呼ぶ。
/// 何もない成分は、ある宣言の残す成分でなければ、その宣言の残す制約 (docs/spec/types.md の「推論」) に何も足さない。
/// 環状の相互再帰では、すべての `μ` を含む成分から、各宣言の内側の矢印の Kind 変数の成分へ辺が出る。そのまま
/// たどると宣言ごとに宣言の数だけ辺を見ることになるので、何もない成分への辺は、その成分が残す成分のときだけ見る。
pub(super) struct Edges {
    /// 成分ごとの隣。番号の順に並べ、重複は除いてある。
    pub all: Vec<Vec<usize>>,
    /// 成分ごとの、何もない成分かどうか。
    pub inert: Vec<bool>,
    /// 成分ごとの、何もない成分ではない隣。
    pub active: Vec<Vec<usize>>,
    /// 成分ごとの、何もない成分で、どこかの宣言の変数を含む隣。誰の変数も含まない何もない成分は、どの宣言にも
    /// 何も足さないので持たない。
    pub owned_inert: Vec<Vec<usize>>,
}

impl Edges {
    /// `all` は成分ごとの1つの向きの隣 (番号の順)、`bounds` はその向きの定数、`owners` は成分ごとの変数を含む宣言の
    /// 数である。`descending` は、隣の成分の番号が自分より大きいことを表す。
    fn new<T>(
        all: Vec<Vec<usize>>,
        bounds: &[Option<T>],
        owners: &[usize],
        descending: bool,
    ) -> Edges {
        let count = all.len();
        // 隣の成分を先に決めるため、隣の番号の側から順に見る
        let order: Vec<usize> = if descending {
            (0..count).rev().collect()
        } else {
            (0..count).collect()
        };
        let mut inert = vec![false; count];
        for component in order {
            debug_assert!(
                all[component]
                    .iter()
                    .all(|&next| (next > component) == descending)
            );
            inert[component] = bounds[component].is_none()
                && all[component]
                    .iter()
                    .all(|&next| inert[next] && owners[next] == 0);
        }
        let active = all
            .iter()
            .map(|list| list.iter().copied().filter(|&next| !inert[next]).collect())
            .collect();
        let owned_inert = all
            .iter()
            .map(|list| {
                list.iter()
                    .copied()
                    .filter(|&next| inert[next] && owners[next] > 0)
                    .collect()
            })
            .collect();
        Edges {
            all,
            inert,
            active,
            owned_inert,
        }
    }
}

impl<T: Level> Graph<T> {
    /// `own` は SCC の宣言ごとの自分の変数である。
    fn new(bounds: &Bounds<T>, own: Vec<Vec<KindVar>>) -> Graph<T> {
        let mut edges = vec![Vec::new(); bounds.vars];
        for &(lower, upper) in &bounds.constraints {
            if let (Bound::Var(a), Bound::Var(b)) = (lower, upper) {
                edges[a.index()].push(b.index());
            }
        }
        let (component, count) = super::graph::component_ids(&edges);
        let mut upward = vec![Vec::new(); count];
        let mut downward = vec![Vec::new(); count];
        for (a, targets) in edges.iter().enumerate() {
            for &b in targets {
                let (from, to) = (component[a], component[b]);
                if from != to {
                    upward[from].push(to);
                    downward[to].push(from);
                }
            }
        }
        for list in upward.iter_mut().chain(downward.iter_mut()) {
            list.sort_unstable();
            list.dedup();
        }
        let mut upper: Vec<Option<T>> = vec![None; count];
        let mut lower: Vec<Option<T>> = vec![None; count];
        for &(l, u) in &bounds.constraints {
            match (l, u) {
                (Bound::Var(v), Bound::Const(c)) => {
                    let slot = &mut upper[component[v.index()]];
                    *slot = Some(slot.map_or(c, |old| old.min(c)));
                }
                (Bound::Const(c), Bound::Var(v)) => {
                    let slot = &mut lower[component[v.index()]];
                    *slot = Some(slot.map_or(c, |old| old.max(c)));
                }
                _ => {}
            }
        }
        // 成分ごとの、変数を含む宣言の数
        let mut owners = vec![0; count];
        let mut last_owner: Vec<Option<usize>> = vec![None; count];
        for (member, vars) in own.iter().enumerate() {
            for var in vars {
                let c = component[var.index()];
                if last_owner[c] != Some(member) {
                    last_owner[c] = Some(member);
                    owners[c] += 1;
                }
            }
        }
        // Tarjan は、成分からたどれる成分に番号を振り終えてからその成分に番号を振る。上向きの隣は番号が小さく、
        // 下向きの隣は番号が大きい
        let upward = Edges::new(upward, &upper, &owners, false);
        let downward = Edges::new(downward, &lower, &owners, true);
        let upward_shortcut =
            Shortcut::new(&upward, &upper, &owners, &last_owner, false, |a, b| {
                a.min(b)
            });
        let downward_shortcut =
            Shortcut::new(&downward, &lower, &owners, &last_owner, true, |a, b| {
                a.max(b)
            });
        let closure = Closure::new(&upward.all, &downward.all, &upper, &lower);
        Graph {
            component,
            upper,
            lower,
            own,
            upward,
            downward,
            upward_shortcut,
            downward_shortcut,
            closure,
            marks: RefCell::new(Marks::new(count)),
        }
    }

    /// `kept`の成分のうち、`up`の向きで何もない成分(小さい順)。`reach`に渡す。`reach`のたびに求め直すと、残す成分の
    /// 数と呼び出しの数の積の時間がかかるので、宣言と向きごとに1回だけ求める。
    #[cfg_attr(
        not(debug_assertions),
        allow(
            dead_code,
            reason = "`residual`の答えを確かめる古い歩きと、その単体テストだけが読む"
        )
    )]
    fn kept_inert(&self, kept: &FxHashMap<usize, Vec<usize>>, up: bool) -> Vec<usize> {
        let edges = if up { &self.upward } else { &self.downward };
        #[expect(clippy::disallowed_methods, reason = "直後に整列する")]
        let mut inert: Vec<usize> = kept.keys().copied().filter(|&c| edges.inert[c]).collect();
        inert.sort_unstable();
        inert
    }

    /// `start`の成分から辺をたどる。`up`なら上向き、そうでなければ下向きである。`kept`の成分には入らずにそこで止まり、
    /// 出会った`kept`の成分と、通った成分(`start`を含む)の定数のうち、上向きなら上限の最小、下向きなら下限の最大を
    /// 返す。止まった成分の先は、その成分の残す制約が受け持つ。`kept_inert`は同じ向きの`Graph::kept_inert`である。
    #[cfg_attr(
        not(debug_assertions),
        allow(
            dead_code,
            reason = "`residual`の答えを確かめる古い歩きと、その単体テストだけが読む"
        )
    )]
    fn reach(
        &self,
        member: usize,
        start: usize,
        kept: &FxHashMap<usize, Vec<usize>>,
        kept_inert: &[usize],
        up: bool,
    ) -> (Vec<usize>, Option<T>) {
        let (edges, bounds, shortcut) = if up {
            (&self.upward, &self.upper, &self.upward_shortcut)
        } else {
            (&self.downward, &self.lower, &self.downward_shortcut)
        };
        let pick = |a: T, b: T| if up { a.min(b) } else { a.max(b) };
        // 何もない成分のうち残す成分は、入らずに止まる成分として見つける。ほかの何もない成分は、入っても定数も
        // 残す成分も見つからないので見ない
        let mut found = Vec::new();
        let mut constant = bounds[start];
        let mut seen = FxHashSet::from_iter([start]);
        let mut work = vec![start];
        while let Some(component) = work.pop() {
            // 何もない隣と何もない残す成分の少ないほうから探す。多くの宣言の残す成分に辺が出る成分でも、宣言ごとに
            // 見る量は自分の変数の数で済む
            let owned = &edges.owned_inert[component];
            if owned.len() <= kept_inert.len() {
                for &next in owned {
                    if kept.contains_key(&next) && seen.insert(next) {
                        found.push(next);
                    }
                }
            } else {
                for &next in kept_inert {
                    if edges.all[component].binary_search(&next).is_ok() && seen.insert(next) {
                        found.push(next);
                    }
                }
            }
            if let Some(c) = shortcut.beyond[component] {
                constant = Some(constant.map_or(c, |old| pick(old, c)));
            }
            let private = &shortcut.private[component];
            let from = private.partition_point(|&(m, _)| m < member);
            let to = private.partition_point(|&(m, _)| m <= member);
            for &next in shortcut.open[component]
                .iter()
                .chain(private[from..to].iter().map(|(_, n)| n))
            {
                if !seen.insert(next) {
                    continue;
                }
                if kept.contains_key(&next) {
                    found.push(next);
                    continue;
                }
                if let Some(c) = bounds[next] {
                    constant = Some(constant.map_or(c, |old| pick(old, c)));
                }
                work.push(next);
            }
        }
        (found, constant)
    }
}

/// 宣言 `member` の自分の変数を含む成分と、その中の自分の変数の `Shape` の番号 (小さい順)。
pub(super) fn kept_components<T>(graph: &Graph<T>, member: usize) -> FxHashMap<usize, Vec<usize>> {
    let mut kept: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
    for (index, var) in graph.own[member].iter().enumerate() {
        kept.entry(graph.component[var.index()])
            .or_default()
            .push(index);
    }
    kept
}

fn var<T>(index: usize) -> Bound<T> {
    Bound::Var(KindVar::from_index(index))
}

/// 宣言 `member` の自分の変数 (`Shape` の番号の順) について残す制約 (docs/spec/types.md の「推論」)。自分の変数を含む成分を
/// 残す成分とし、残さない成分を通り抜けて最初に出会う残す成分までをたどる。同じ成分に入った自分の変数は等しいので、
/// 等しいことを輪で表し、境界をそのすべてに付ける。結果の変数は `Shape` の番号である。
///
/// 歩くのは2つの残す成分の間にある成分だけで、その外の定数はグラフごとのまとめから引く。印を付ける時間は、残す成分の
/// 下で番号が残す成分の最大以下の成分の数に比例する。歩きは残す成分ごとに、そこから届く印のある成分を訪ねるので、
/// 多くの残す成分が同じ印のある成分を共有すると、残す成分の数と印のある成分の数の積の時間がかかる。
fn residual<T: Level>(graph: &Graph<T>, member: usize) -> Vec<(Bound<T>, Bound<T>)> {
    let kept = kept_components(graph, member);
    let out = {
        let mut marks = graph.marks.borrow_mut();
        marks.mark(graph, &kept);
        assemble(&kept, |component, up| {
            marks.walk(graph, &kept, component, up)
        })
    };
    // 古い歩きと答えを比べる。古い歩きは成分の数の2乗の時間がかかるので、2,048成分を超えるグラフでは比べない。
    // 古い歩きを消すときに、この比べも消す
    #[cfg(debug_assertions)]
    if graph.upward.all.len() <= 2_048 {
        assert_eq!(
            out,
            residual_old(graph, member),
            "the interval residual of member {member} differs from the old walk"
        );
    }
    out
}

/// 前の`residual`。`residual`の答えを確かめるためだけに残す。
#[cfg(debug_assertions)]
fn residual_old<T: Level>(graph: &Graph<T>, member: usize) -> Vec<(Bound<T>, Bound<T>)> {
    let kept = kept_components(graph, member);
    let (inert_up, inert_down) = (
        graph.kept_inert(&kept, true),
        graph.kept_inert(&kept, false),
    );
    assemble(&kept, |component, up| {
        let inert = if up { &inert_up } else { &inert_down };
        graph.reach(member, component, &kept, inert, up)
    })
}

/// 残す成分ごとに`reach`で両方の向きに歩き、残す制約を正規形に並べる。`reach`は`Graph::reach`と同じものを返す。
fn assemble<T: Level>(
    kept: &FxHashMap<usize, Vec<usize>>,
    mut reach: impl FnMut(usize, bool) -> (Vec<usize>, Option<T>),
) -> Vec<(Bound<T>, Bound<T>)> {
    let mut out = Vec::new();
    #[expect(
        clippy::iter_over_hash_type,
        reason = "制約は最後に鍵で整列して重複を除く。鍵が同じなら制約も同じなので、回る順は結果に届かない"
    )]
    for (&component, shapes) in kept {
        if shapes.len() >= 2 {
            for pair in shapes.windows(2) {
                out.push((var(pair[0]), var(pair[1])));
            }
            out.push((var(shapes[shapes.len() - 1]), var(shapes[0])));
        }
        let (targets, upper) = reach(component, true);
        for target in targets {
            out.push((var(shapes[0]), var(kept[&target][0])));
        }
        let (_, lower) = reach(component, false);
        for &shape in shapes {
            if let Some(c) = upper {
                out.push((var(shape), Bound::Const(c)));
            }
            // 下限が束の最小元なら何も言わないので省く
            if let Some(c) = lower.filter(|c| *c != T::BOTTOM) {
                out.push((Bound::Const(c), var(shape)));
            }
        }
    }
    // 正規形にする。同じ意味のスキームが同じ値になり、表示の並びも変数の順になる
    out.sort_by_key(|&(lower, upper)| match (lower, upper) {
        (Bound::Var(a), Bound::Var(b)) => (a.index(), 0, b.index()),
        (Bound::Var(a), Bound::Const(_)) => (a.index(), 1, 0),
        (Bound::Const(_), Bound::Var(b)) => (b.index(), 2, 0),
        (Bound::Const(_), Bound::Const(_)) => (usize::MAX, 3, 0),
    });
    out.dedup();
    out
}

/// 表の制約から、`keep` の変数について残す制約を求める。表の単体テストが使う。
#[cfg(test)]
pub(crate) fn residual_of<T: Level>(
    bounds: &Bounds<T>,
    keep: &[KindVar],
) -> Vec<(Bound<T>, Bound<T>)> {
    residual(&Graph::new(bounds, vec![keep.to_vec()]), 0)
}

/// 表の制約と持ち越しの制約から、宣言`member`のスキームに残す持ち越しの制約を求める。表の単体テストが使う。
#[cfg(test)]
fn carry_residual(
    carries: &[&Carry],
    lin_graph: &Graph<Linearity>,
    mult_graph: &Graph<Multiplicity>,
    member: usize,
) -> Vec<Carry> {
    CarryPairs::new(carries, lin_graph, mult_graph).of(lin_graph, mult_graph, member)
}

/// SCCの持ち越しの制約から、メンバーごとのスキームに残す持ち越しの制約を引く表(docs/spec/types.mdの「推論」)。
/// 持ち越しの各辺は、SCCの制約で下にある、そのメンバーの多相化する変数すべてと、下にあれば束の最大の定数
/// (値の側は`Lin`、rowの側は`Multi`)に置き換わる。組の由来は、両辺でその組の上にある持ち越しのうち最も早いものである
/// (docs/implementation/diagnostics.mdのE3006)。
///
/// 自分の変数を含む成分(どのメンバーのものでもよい)を「的」と呼ぶ。下に的がない成分は何も足さないので、どちらの
/// 歩きもそこへは入らない。rowの側は、違う成分ごとに1回下って的を集める。値の側は、rowの側の的ごとに、そこへ届く
/// 持ち越しを早い順に1回だけ下り、値の側の的ごとに最初に届いた持ち越しを記録する。時間はグラフの大きさと、
/// 違うrowの成分ごとの下の成分の数の和と、rowの的ごとに、そこへ届く持ち越しの下の成分の数の和と、出力の大きさの和に
/// 比例する。これに、メンバーごとの読みの時間が加わる。メンバーは自分のrowの成分と`Multi`ごとに、記録の列と自分の値の
/// 側の成分の数に1を足したものの短いほうだけを回す。そのため読みは、出力が空でも、(rowの成分の数 + 1) × (値の側の
/// 成分の数 + 1)までかかりうる。どちらの数も、そのメンバーの型の変数の数で抑えられる。
struct CarryPairs<'c> {
    /// 持ち越しを、由来が早い順(同じなら元の順)に並べたもの。この列の位置を順位と呼ぶ。
    ranked: Vec<&'c Carry>,
    /// rowの側の的(成分の番号か、`Multi`を表す`mult_top`)ごとの、値の側の的(成分の番号か、`Lin`を表す`lin_top`)と、
    /// そこへ最初に届く持ち越しの順位。
    pairs: Vec<Vec<(usize, u32)>>,
    /// `pairs`を値の側の的で引く表。メンバーの値の側の成分が`pairs`の列より少ないときに使い、使う的だけで作る。
    index: Vec<Option<FxHashMap<usize, u32>>>,
    lin_top: usize,
    mult_top: usize,
}

impl<'c> CarryPairs<'c> {
    fn new(
        carries: &[&'c Carry],
        lin_graph: &Graph<Linearity>,
        mult_graph: &Graph<Multiplicity>,
    ) -> CarryPairs<'c> {
        let mut ranked = carries.to_vec();
        ranked.sort_by(|a, b| origin_order(&a.origin, &b.origin));
        let (lin_top, mult_top) = (lin_graph.closure.up.len(), mult_graph.closure.up.len());
        let mut lin_walk = Targets::new(lin_graph);
        let mut mult_walk = Targets::new(mult_graph);
        // rowの側の的ごとに、そこへ届く持ち越しの順位を早い順に並べる
        let mut reaching: Vec<Vec<u32>> = vec![Vec::new(); mult_top + 1];
        let mut below: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
        for (rank, carry) in ranked.iter().enumerate() {
            let targets: &[usize] = match carry.mult {
                Bound::Const(c) if c == Multiplicity::TOP => &[mult_top],
                Bound::Const(_) => &[],
                Bound::Var(v) => {
                    let component = mult_graph.component[v.index()];
                    below.entry(component).or_insert_with(|| {
                        let mut found = Vec::new();
                        mult_walk.descend(mult_graph, component, |target| found.push(target));
                        if mult_graph.closure.down[component] == Some(Multiplicity::TOP) {
                            found.push(mult_top);
                        }
                        found
                    })
                }
            };
            for &target in targets {
                reaching[target].push(rank as u32);
            }
        }
        let mut pairs: Vec<Vec<(usize, u32)>> = vec![Vec::new(); mult_top + 1];
        for (row, ranks) in reaching.iter().enumerate() {
            if ranks.is_empty() {
                continue;
            }
            // 早い持ち越しが先に印を付けるので、印のある成分の下の的には、もっと早い持ち越しがすでに届いている
            lin_walk.start();
            let mut top_found = false;
            for &rank in ranks {
                let lin = ranked[rank as usize].lin;
                let list = &mut pairs[row];
                // 両辺が定数の組は、その本体の中の違反で、解いたときに報告済みである
                if row != mult_top && !top_found && reaches_top(lin_graph, lin) {
                    top_found = true;
                    list.push((lin_top, rank));
                }
                if let Bound::Var(v) = lin {
                    lin_walk.enter(lin_graph, lin_graph.component[v.index()], |target| {
                        list.push((target, rank));
                    });
                }
            }
        }
        CarryPairs {
            ranked,
            index: vec![None; pairs.len()],
            pairs,
            lin_top,
            mult_top,
        }
    }

    /// 宣言`member`のスキームに残す持ち越しの制約。結果の変数は`Shape`の番号で、正規形の順に並ぶ。
    fn of(
        &mut self,
        lin_graph: &Graph<Linearity>,
        mult_graph: &Graph<Multiplicity>,
        member: usize,
    ) -> Vec<Carry> {
        let lin_kept = kept_components(lin_graph, member);
        let mult_kept = kept_components(mult_graph, member);
        let mut out = Vec::new();
        #[expect(
            clippy::disallowed_methods,
            reason = "組は最後に正規形の鍵で整列し、鍵はどの組でも違うので、回る順は結果に届かない"
        )]
        let rows: Vec<usize> = mult_kept.keys().copied().collect();
        for row in rows.into_iter().chain([self.mult_top]) {
            for (value, rank) in self.found(row, &lin_kept) {
                let origin = &self.ranked[rank as usize].origin;
                let lins: Vec<Bound<Linearity>> = if value == self.lin_top {
                    vec![Bound::Const(Linearity::TOP)]
                } else {
                    lin_kept[&value].iter().map(|&shape| var(shape)).collect()
                };
                let mults: Vec<Bound<Multiplicity>> = if row == self.mult_top {
                    vec![Bound::Const(Multiplicity::TOP)]
                } else {
                    mult_kept[&row].iter().map(|&shape| var(shape)).collect()
                };
                for &lin in &lins {
                    for &mult in &mults {
                        out.push(Carry {
                            lin,
                            mult,
                            origin: origin.clone(),
                        });
                    }
                }
            }
        }
        out.sort_by_key(|carry| (bound_key(carry.lin), bound_key(carry.mult)));
        out
    }

    /// rowの側の的`row`の組のうち、値の側がこのメンバーの成分か`Lin`のもの。`pairs`の列とメンバーの成分の短いほうを回す。
    /// 多くのメンバーが1つの的を共有すると、列を毎回回す時間はメンバーの数と列の長さの積になるためである。
    fn found(&mut self, row: usize, kept: &FxHashMap<usize, Vec<usize>>) -> Vec<(usize, u32)> {
        let list = &self.pairs[row];
        let lin_top = self.lin_top;
        if list.len() <= kept.len() + 1 {
            return list
                .iter()
                .copied()
                .filter(|(value, _)| *value == lin_top || kept.contains_key(value))
                .collect();
        }
        let index = self.index[row].get_or_insert_with(|| list.iter().copied().collect());
        #[expect(
            clippy::disallowed_methods,
            reason = "呼ぶ側は組を最後に正規形の鍵で整列するので、回る順は結果に届かない"
        )]
        let found = kept
            .keys()
            .copied()
            .chain([lin_top])
            .filter_map(|value| index.get(&value).map(|&rank| (value, rank)))
            .collect();
        found
    }
}

/// 値の側の辺`bound`の下に`Lin`があるか。
fn reaches_top(graph: &Graph<Linearity>, bound: Bound<Linearity>) -> bool {
    match bound {
        Bound::Const(c) => c == Linearity::TOP,
        Bound::Var(v) => graph.closure.down[graph.component[v.index()]] == Some(Linearity::TOP),
    }
}

/// 持ち越しの表が下向きに歩くときの印。印は世代の数えで、歩きの組ごとに世代を進めるので、消す時間はかからない。
struct Targets {
    /// 成分ごとの、自分の変数(どのメンバーのものでもよい)を含むか。
    owned: Vec<bool>,
    /// 成分ごとの、自分か下に`owned`の成分があるか。
    useful: Vec<bool>,
    generation: u32,
    seen: Vec<u32>,
    work: Vec<usize>,
}

impl Targets {
    fn new<T>(graph: &Graph<T>) -> Targets {
        let count = graph.downward.all.len();
        let mut owned = vec![false; count];
        for var in graph.own.iter().flatten() {
            owned[graph.component[var.index()]] = true;
        }
        // 下の隣は番号が大きいので、番号の大きいほうから決める
        let mut useful = owned.clone();
        for component in (0..count).rev() {
            if !useful[component] {
                useful[component] = graph.downward.all[component].iter().any(|&next| {
                    debug_assert!(next > component, "a downward neighbour has a larger number");
                    useful[next]
                });
            }
        }
        Targets {
            owned,
            useful,
            generation: 0,
            seen: vec![0; count],
            work: Vec::new(),
        }
    }

    /// 印を消して新しい歩きの組を始める。
    fn start(&mut self) {
        next_generation(&mut self.generation, &mut [&mut self.seen]);
    }

    /// 印を消してから`enter`する。
    fn descend<T>(&mut self, graph: &Graph<T>, start: usize, found: impl FnMut(usize)) {
        self.start();
        self.enter(graph, start, found);
    }

    /// `start`から下向きに、印のない成分を歩いて印を付け、出会った`owned`の成分を`found`に渡す。下に`owned`の成分がない
    /// 成分には入らない。
    fn enter<T>(&mut self, graph: &Graph<T>, start: usize, mut found: impl FnMut(usize)) {
        let generation = self.generation;
        if !self.useful[start] || self.seen[start] == generation {
            return;
        }
        self.seen[start] = generation;
        self.work.push(start);
        while let Some(component) = self.work.pop() {
            if self.owned[component] {
                found(component);
            }
            for &next in &graph.downward.all[component] {
                if self.useful[next] && self.seen[next] != generation {
                    self.seen[next] = generation;
                    self.work.push(next);
                }
            }
        }
    }
}

/// 持ち越しの制約の片側のうち、残す組を決める部分。変数は成分だけで決まる。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum SideKey<T> {
    Component(usize),
    Const(T),
}

fn side_key<T: Level>(graph: &Graph<T>, bound: Bound<T>) -> SideKey<T> {
    match bound {
        Bound::Var(v) => SideKey::Component(graph.component[v.index()]),
        Bound::Const(c) => SideKey::Const(c),
    }
}

/// 両側の鍵が同じ持ち越しの制約をまとめる。由来が最も早いものを残し、同じならば先のものを残して、元の順で返す。
/// 組ごとに`CarryPairs`は、届く制約のうち由来が最も早く、同じなら順で最初のものを残す。その制約は自分の鍵でも最初の
/// 最も早い制約で、まとめた後も元の順を保つので、結果は変わらない。まとめないと、鍵の同じ制約がどれも、届くrowの的ごとの
/// 列に入るので、重なった制約の数とrowの的の数の積だけ時間が増える。輪では各メンバーが同じ鍵の制約を持ち込むので、
/// 重なった制約の数はメンバーの数に比例する。
fn distinct_carries<'c>(
    carries: &'c [Carry],
    lin_graph: &Graph<Linearity>,
    mult_graph: &Graph<Multiplicity>,
) -> Vec<&'c Carry> {
    let mut slot: FxHashMap<(SideKey<Linearity>, SideKey<Multiplicity>), usize> =
        FxHashMap::default();
    let mut chosen: Vec<usize> = Vec::new();
    for (index, carry) in carries.iter().enumerate() {
        let key = (
            side_key(lin_graph, carry.lin),
            side_key(mult_graph, carry.mult),
        );
        match slot.get(&key) {
            Some(&s) => {
                if earlier(&carry.origin, &carries[chosen[s]].origin) {
                    chosen[s] = index;
                }
            }
            None => {
                slot.insert(key, chosen.len());
                chosen.push(index);
            }
        }
    }
    chosen.sort_unstable();
    chosen.into_iter().map(|index| &carries[index]).collect()
}

/// 由来の位置の比べ方。ファイル、範囲の始まり、終わりの順に比べ、報告する由来のないものは後に置く。
fn origin_order(a: &Provenance, b: &Provenance) -> std::cmp::Ordering {
    let key = |origin: &KindOrigin| {
        (
            origin.span.file,
            origin.span.range.start(),
            origin.span.range.end(),
        )
    };
    match (a.origin(), b.origin()) {
        (Some(a), Some(b)) => key(a).cmp(&key(b)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

/// `a`の由来が`b`より前か。
fn earlier(a: &Provenance, b: &Provenance) -> bool {
    origin_order(a, b) == std::cmp::Ordering::Less
}

/// 正規形の並びの鍵。変数を番号の順に、定数より前に置く。
fn bound_key<T: Level>(bound: Bound<T>) -> (u8, usize, Option<T>) {
    match bound {
        Bound::Var(v) => (0, v.index(), None),
        Bound::Const(c) => (1, 0, Some(c)),
    }
}

#[cfg(test)]
mod tests {
    use eml_diagnostics::TextRange;
    use eml_hir::FunctionId;
    use eml_hir::ModuleId;
    use la_arena::{Idx, RawIdx};

    use super::*;
    use crate::kind::problem::Instance;
    use crate::kind::{CallKind, CarriedValue, InnerLabel};

    fn lattice<T>() -> Bounds<T> {
        Bounds::default()
    }

    fn function(index: u32) -> ValueItem {
        ValueItem::Function(FunctionId::new(
            ModuleId::from_raw(RawIdx::from(0)),
            Idx::from_raw(RawIdx::from(index)),
        ))
    }

    /// 単体テストの由来のファイル。どのテストも1つのファイルの中の位置だけを使う。
    fn at(start: u32, end: u32) -> Span {
        Span {
            file: eml_diagnostics::SourceFiles::new().add("test.em", ""),
            range: range(start, end),
        }
    }

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(start.into(), end.into())
    }

    #[test]
    fn a_residual_carry_replaces_internal_variables_with_kept_ones() {
        let mut linearity = lattice::<Linearity>();
        let a = linearity.fresh();
        let internal = linearity.fresh();
        linearity.require(Bound::Var(a), Bound::Var(internal), Provenance::Declaration);
        let mut multiplicity = lattice::<Multiplicity>();
        let e = multiplicity.fresh();
        let inner = multiplicity.fresh();
        multiplicity.require(Bound::Var(e), Bound::Var(inner), Provenance::Declaration);
        let carries = [Carry {
            lin: Bound::Var(internal),
            mult: Bound::Var(inner),
            origin: Provenance::Declaration,
        }];
        assert_eq!(
            carry_residual(
                &carries.iter().collect::<Vec<_>>(),
                &Graph::new(&linearity, vec![vec![a]]),
                &Graph::new(&multiplicity, vec![vec![e]]),
                0
            ),
            vec![Carry {
                lin: Bound::Var(a),
                mult: Bound::Var(e),
                origin: Provenance::Declaration,
            }]
        );
    }

    #[test]
    fn a_residual_carry_keeps_one_constant_side() {
        let mut linearity = lattice::<Linearity>();
        let internal = linearity.fresh();
        linearity.require(
            Bound::Const(Linearity::Lin),
            Bound::Var(internal),
            Provenance::Declaration,
        );
        let mut multiplicity = lattice::<Multiplicity>();
        let e = multiplicity.fresh();
        let carries = [
            Carry {
                lin: Bound::Var(internal),
                mult: Bound::Var(e),
                origin: Provenance::Declaration,
            },
            Carry {
                lin: Bound::Const(Linearity::Lin),
                mult: Bound::Const(Multiplicity::Multi),
                origin: Provenance::Declaration,
            },
        ];
        assert_eq!(
            carry_residual(
                &carries.iter().collect::<Vec<_>>(),
                &Graph::new(&linearity, vec![vec![]]),
                &Graph::new(&multiplicity, vec![vec![e]]),
                0
            ),
            vec![Carry {
                lin: Bound::Const(Linearity::Lin),
                mult: Bound::Var(e),
                origin: Provenance::Declaration,
            }]
        );
    }

    #[test]
    fn unconstrained_variables_take_the_bottom() {
        let mut lattice = lattice::<Linearity>();
        let v = lattice.fresh();
        assert_eq!(solve(&lattice).0[v.index()], Linearity::Unr);
    }

    #[test]
    fn lower_bounds_propagate_through_chains() {
        let mut lattice = lattice::<Linearity>();
        let a = lattice.fresh();
        let b = lattice.fresh();
        lattice.require(Bound::Var(a), Bound::Var(b), Provenance::Declaration);
        lattice.require(
            Bound::Const(Linearity::Lin),
            Bound::Var(a),
            Provenance::Declaration,
        );
        assert_eq!(
            solve(&lattice),
            (vec![Linearity::Lin, Linearity::Lin], vec![])
        );
    }

    #[test]
    fn an_upper_bound_below_the_solution_is_reported() {
        let mut lattice = lattice::<Multiplicity>();
        let a = lattice.fresh();
        lattice.require(
            Bound::Const(Multiplicity::Multi),
            Bound::Var(a),
            Provenance::Declaration,
        );
        lattice.require(
            Bound::Var(a),
            Bound::Const(Multiplicity::Once),
            Provenance::Declaration,
        );
        assert_eq!(solve(&lattice).1, vec![1]);
    }

    #[test]
    fn residual_constraints_pass_through_internal_variables() {
        let mut lattice = lattice::<Linearity>();
        let a = lattice.fresh();
        let b = lattice.fresh();
        let internal = lattice.fresh();
        lattice.require(Bound::Var(a), Bound::Var(internal), Provenance::Declaration);
        lattice.require(
            Bound::Var(internal),
            Bound::Const(Linearity::Unr),
            Provenance::Declaration,
        );
        lattice.require(Bound::Var(a), Bound::Var(b), Provenance::Declaration);
        assert_eq!(
            residual_of(&lattice, &[a, b]),
            vec![
                (Bound::Var(a), Bound::Var(b)),
                (Bound::Var(a), Bound::Const(Linearity::Unr)),
            ]
        );
    }

    #[test]
    fn residual_lower_bounds_above_the_bottom_are_kept() {
        let mut lattice = lattice::<Linearity>();
        let c = lattice.fresh();
        let internal = lattice.fresh();
        lattice.require(
            Bound::Const(Linearity::Lin),
            Bound::Var(internal),
            Provenance::Declaration,
        );
        lattice.require(Bound::Var(internal), Bound::Var(c), Provenance::Declaration);
        lattice.require(
            Bound::Const(Linearity::Unr),
            Bound::Var(c),
            Provenance::Declaration,
        );
        assert_eq!(
            residual_of(&lattice, &[c]),
            vec![(Bound::Const(Linearity::Lin), Bound::Var(c))]
        );
    }

    #[test]
    fn copied_constraints_use_the_new_variables() {
        let mut problem = KindProblem::default();
        let a = problem.lin.fresh();
        let copy = problem.lin.fresh();
        problem.instances.push(Instance {
            decl: function(1),
            lin: vec![copy],
            mult: vec![],
            origin: Provenance::Declaration,
        });
        let scheme = KindScheme {
            lin: vec![(
                Bound::Const(Linearity::Lin),
                Bound::Var(KindVar::from_index(0)),
            )],
            ..KindScheme::default()
        };
        let schemes = FxHashMap::from_iter([(function(1), scheme)]);
        let merged = merge(&[(function(0), &problem)], &schemes);
        let values = solve(&merged.lin).0;
        assert_eq!(values[copy.index()], Linearity::Lin);
        assert_eq!(values[a.index()], Linearity::Unr);
    }

    #[test]
    fn two_copies_get_disjoint_auxiliary_variables() {
        // スキームは宣言自身の変数0と補助の変数1を持ち、0 ≤ 1 ≤ Unrである。2つの写しの補助の変数は別々の新しい変数に
        // なるので、片方の写しの値がもう片方に届かない
        let scheme = KindScheme {
            lin: vec![
                (
                    Bound::Var(KindVar::from_index(0)),
                    Bound::Var(KindVar::from_index(1)),
                ),
                (
                    Bound::Var(KindVar::from_index(1)),
                    Bound::Const(Linearity::Unr),
                ),
            ],
            aux_lin: 1,
            ..KindScheme::default()
        };
        let mut problem = KindProblem::default();
        let copies = [problem.lin.fresh(), problem.lin.fresh()];
        for copy in copies {
            problem.instances.push(Instance {
                decl: function(1),
                lin: vec![copy],
                mult: vec![],
                origin: Provenance::Declaration,
            });
        }
        let schemes = FxHashMap::from_iter([(function(1), scheme)]);
        let merged = merge(&[(function(0), &problem)], &schemes);
        assert_eq!(merged.lin.vars, 4);
        let var = |index| Bound::Var(KindVar::from_index(index));
        assert_eq!(
            merged.lin.constraints,
            [
                (var(0), var(2)),
                (var(2), Bound::Const(Linearity::Unr)),
                (var(1), var(3)),
                (var(3), Bound::Const(Linearity::Unr)),
            ]
        );
    }

    #[test]
    fn a_carry_breaks_only_when_the_value_is_linear_and_the_row_is_multi() {
        let carry = |lin, mult| Carry {
            lin,
            mult,
            origin: Provenance::Declaration,
        };
        let carries = [
            carry(Bound::Var(KindVar(0)), Bound::Var(KindVar(0))),
            carry(Bound::Const(Linearity::Lin), Bound::Var(KindVar(1))),
            carry(Bound::Var(KindVar(1)), Bound::Const(Multiplicity::Multi)),
        ];
        let lin = [Linearity::Lin, Linearity::Unr];
        let mult = [Multiplicity::Multi, Multiplicity::Once];
        assert_eq!(violated_carries(&carries, &lin, &mult), vec![0]);
    }

    #[test]
    fn a_worklist_reaches_the_end_of_a_chain_given_in_reverse() {
        let mut lattice = lattice::<Multiplicity>();
        let vars: Vec<KindVar> = (0..4).map(|_| lattice.fresh()).collect();
        for pair in vars.windows(2).rev() {
            lattice.require(
                Bound::Var(pair[0]),
                Bound::Var(pair[1]),
                Provenance::Declaration,
            );
        }
        lattice.require(
            Bound::Const(Multiplicity::Multi),
            Bound::Var(vars[0]),
            Provenance::Declaration,
        );
        assert_eq!(solve(&lattice).0, vec![Multiplicity::Multi; 4]);
    }

    #[test]
    fn kept_variables_in_one_cycle_get_the_same_bounds() {
        let mut lattice = lattice::<Linearity>();
        let x = lattice.fresh();
        let y = lattice.fresh();
        let internal = lattice.fresh();
        lattice.require(Bound::Var(x), Bound::Var(y), Provenance::Declaration);
        lattice.require(Bound::Var(y), Bound::Var(internal), Provenance::Declaration);
        lattice.require(Bound::Var(internal), Bound::Var(x), Provenance::Declaration);
        lattice.require(
            Bound::Var(internal),
            Bound::Const(Linearity::Unr),
            Provenance::Declaration,
        );
        assert_eq!(
            residual_of(&lattice, &[x, y]),
            vec![
                (Bound::Var(x), Bound::Var(y)),
                (Bound::Var(x), Bound::Const(Linearity::Unr)),
                (Bound::Var(y), Bound::Var(x)),
                (Bound::Var(y), Bound::Const(Linearity::Unr)),
            ]
        );
    }

    #[test]
    fn a_shared_component_reaches_only_the_components_that_matter_to_each_member() {
        // 環状の相互再帰の形。3つの宣言の μ が1つの成分になり、そこから各宣言の m へ辺が出る。m₁ だけに上限がある
        let mut lattice = lattice::<Linearity>();
        let mus: Vec<KindVar> = (0..3).map(|_| lattice.fresh()).collect();
        let ms: Vec<KindVar> = (0..3).map(|_| lattice.fresh()).collect();
        for i in 0..3 {
            lattice.require(
                Bound::Var(mus[i]),
                Bound::Var(mus[(i + 1) % 3]),
                Provenance::Declaration,
            );
            lattice.require(
                Bound::Var(mus[i]),
                Bound::Var(ms[i]),
                Provenance::Declaration,
            );
        }
        lattice.require(
            Bound::Var(ms[1]),
            Bound::Const(Linearity::Unr),
            Provenance::Declaration,
        );
        let graph = Graph::new(&lattice, (0..3).map(|i| vec![mus[i], ms[i]]).collect());
        let mu = Bound::Var(KindVar::from_index(0));
        let m = Bound::Var(KindVar::from_index(1));
        let unr = Bound::Const(Linearity::Unr);
        // m₁ の成分はほかの宣言には残す成分でないので、通り抜けて上限を集める
        assert_eq!(residual(&graph, 0), vec![(mu, m), (mu, unr)]);
        // 自分の m₁ の成分で止まるので、μ には上限が付かず、m に付く
        assert_eq!(residual(&graph, 1), vec![(mu, m), (m, unr)]);
        assert_eq!(residual(&graph, 2), vec![(mu, m), (mu, unr)]);
    }

    #[test]
    fn a_join_variable_between_the_shared_component_and_a_member_is_walked_only_where_it_matters() {
        // 上と同じ環で、μから各宣言のmへ、どの宣言のものでもないjoinの変数κを通って辺が出る。κ₀とκ₂は自分の
        // 宣言だけの成分で、κ₁はm₁の上限に届くのでそうでない
        let mut lattice = lattice::<Linearity>();
        let mus: Vec<KindVar> = (0..3).map(|_| lattice.fresh()).collect();
        let ms: Vec<KindVar> = (0..3).map(|_| lattice.fresh()).collect();
        let joins: Vec<KindVar> = (0..3).map(|_| lattice.fresh()).collect();
        for i in 0..3 {
            lattice.require(
                Bound::Var(mus[i]),
                Bound::Var(mus[(i + 1) % 3]),
                Provenance::Declaration,
            );
            lattice.require(Bound::Var(mus[i]), Bound::Var(joins[i]), Provenance::Join);
            lattice.require(
                Bound::Var(joins[i]),
                Bound::Var(ms[i]),
                Provenance::Declaration,
            );
        }
        lattice.require(
            Bound::Var(ms[1]),
            Bound::Const(Linearity::Unr),
            Provenance::Declaration,
        );
        let graph = Graph::new(&lattice, (0..3).map(|i| vec![mus[i], ms[i]]).collect());
        let shared = graph.component[mus[0].index()];
        let joined = |i: usize| graph.component[joins[i].index()];
        assert_eq!(
            graph.upward_shortcut.private[shared],
            vec![(0, joined(0)), (2, joined(2))]
        );
        assert_eq!(graph.upward_shortcut.open[shared], vec![joined(1)]);
        let mu = Bound::Var(KindVar::from_index(0));
        let m = Bound::Var(KindVar::from_index(1));
        let unr = Bound::Const(Linearity::Unr);
        // 自分のκは通り抜けてmに届き、κ₁からはm₁の上限だけを集める
        assert_eq!(residual(&graph, 0), vec![(mu, m), (mu, unr)]);
        assert_eq!(residual(&graph, 1), vec![(mu, m), (m, unr)]);
        assert_eq!(residual(&graph, 2), vec![(mu, m), (mu, unr)]);
    }

    #[test]
    fn the_levels_are_listed_in_their_order() {
        fn listed<T: Level>() {
            assert!(T::ALL.is_sorted());
            for (rank, level) in T::ALL.iter().enumerate() {
                assert_eq!(level.rank(), rank);
            }
        }
        listed::<Linearity>();
        listed::<Multiplicity>();
    }

    #[test]
    fn unmarked_neighbours_at_different_levels_give_the_tightest_bounds() {
        // 残す成分`k1`と`k2`の間に内側の`m`がある。`k1`と`m`はどちらも、残す成分に届かない上の隣と下の隣を
        // 水準の違う定数とともに持つので、上限は最も小さい水準、下限は最も大きい水準になる。`k2`の上には何もない
        fn check<T: Level>() {
            let mut lattice = lattice::<T>();
            let k1 = lattice.fresh();
            let middle = lattice.fresh();
            let k2 = lattice.fresh();
            let d = || Provenance::Declaration;
            lattice.require(Bound::Var(k1), Bound::Var(middle), d());
            lattice.require(Bound::Var(middle), Bound::Var(k2), d());
            for &start in &[k1, middle] {
                for &level in T::ALL {
                    let above = lattice.fresh();
                    lattice.require(Bound::Var(start), Bound::Var(above), d());
                    lattice.require(Bound::Var(above), Bound::Const(level), d());
                    let below = lattice.fresh();
                    lattice.require(Bound::Var(below), Bound::Var(start), d());
                    lattice.require(Bound::Const(level), Bound::Var(below), d());
                }
            }
            let (low, high) = (T::ALL[0], T::ALL[T::ALL.len() - 1]);
            let k = |index: usize| Bound::Var(KindVar::from_index(index));
            assert_eq!(
                residual_of(&lattice, &[k1, k2]),
                vec![
                    (k(0), k(1)),
                    (k(0), Bound::Const(low)),
                    (Bound::Const(high), k(0)),
                    (Bound::Const(high), k(1)),
                ]
            );
        }
        check::<Linearity>();
        check::<Multiplicity>();
    }

    /// 決まった種から作る乱数。テストは種ごとに同じグラフを作る。
    struct Seeded(u64);

    impl Seeded {
        fn below(&mut self, n: usize) -> usize {
            // splitmix64
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) % n as u64) as usize
        }
    }

    /// 変数のグラフの上で、規則をそのまま書いた残す制約。どの変数からどの変数に届くかを1つずつ歩いて求め、成分も
    /// 近道も使わない。自分の変数と互いに届く変数がその変数の残す成分に入り、残す成分ごとに、ほかの残す成分に
    /// 入らずに届く変数の定数をまとめる。
    fn naive_residual<T: Level>(bounds: &Bounds<T>, own: &[KindVar]) -> Vec<(Bound<T>, Bound<T>)> {
        let n = bounds.vars;
        let mut up: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut upper: Vec<Option<T>> = vec![None; n];
        let mut lower: Vec<Option<T>> = vec![None; n];
        for &(l, u) in &bounds.constraints {
            match (l, u) {
                (Bound::Var(a), Bound::Var(b)) => up[a.index()].push(b.index()),
                (Bound::Var(a), Bound::Const(c)) => {
                    upper[a.index()] = pick(upper[a.index()], Some(c), true)
                }
                (Bound::Const(c), Bound::Var(b)) => {
                    lower[b.index()] = pick(lower[b.index()], Some(c), false)
                }
                _ => {}
            }
        }
        let mut down: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (a, list) in up.iter().enumerate() {
            for &b in list {
                down[b].push(a);
            }
        }
        let reach = |from: usize, edges: &[Vec<usize>]| {
            let mut seen = vec![false; n];
            let mut work = vec![from];
            seen[from] = true;
            while let Some(v) = work.pop() {
                for &w in &edges[v] {
                    if !seen[w] {
                        seen[w] = true;
                        work.push(w);
                    }
                }
            }
            seen
        };
        let reaches: Vec<Vec<bool>> = (0..n).map(|v| reach(v, &up)).collect();
        // 変数ごとの残す成分の番号。番号は、その成分の最初の自分の変数の`Shape`の番号である
        let mut class: Vec<Option<usize>> = vec![None; n];
        let mut shapes: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
        for (shape, var) in own.iter().enumerate() {
            let o = var.index();
            let head = class[o].unwrap_or(shape);
            for v in 0..n {
                if reaches[o][v] && reaches[v][o] {
                    class[v] = Some(head);
                }
            }
            shapes.entry(head).or_default().push(shape);
        }
        let gather = |head: usize, edges: &[Vec<usize>], constants: &[Option<T>], is_up: bool| {
            let mut seen = vec![false; n];
            let mut work: Vec<usize> = (0..n).filter(|&v| class[v] == Some(head)).collect();
            for &v in &work {
                seen[v] = true;
            }
            let (mut found, mut constant) = (Vec::new(), None);
            while let Some(v) = work.pop() {
                constant = pick(constant, constants[v], is_up);
                for &w in &edges[v] {
                    if seen[w] {
                        continue;
                    }
                    seen[w] = true;
                    match class[w] {
                        Some(other) if other != head => found.push(other),
                        _ => work.push(w),
                    }
                }
            }
            (found, constant)
        };
        let mut out = Vec::new();
        #[expect(clippy::iter_over_hash_type, reason = "最後に整列して重複を除く")]
        for (&head, list) in &shapes {
            if list.len() >= 2 {
                for pair in list.windows(2) {
                    out.push((var(pair[0]), var(pair[1])));
                }
                out.push((var(list[list.len() - 1]), var(list[0])));
            }
            let (found, upper) = gather(head, &up, &upper, true);
            for other in found {
                out.push((var(list[0]), var(other)));
            }
            let (_, lower) = gather(head, &down, &lower, false);
            for &shape in list {
                if let Some(c) = upper {
                    out.push((var(shape), Bound::Const(c)));
                }
                if let Some(c) = lower.filter(|c| *c != T::BOTTOM) {
                    out.push((Bound::Const(c), var(shape)));
                }
            }
        }
        out.sort_by_key(|&(lower, upper)| match (lower, upper) {
            (Bound::Var(a), Bound::Var(b)) => (a.index(), 0, b.index()),
            (Bound::Var(a), Bound::Const(_)) => (a.index(), 1, 0),
            (Bound::Const(_), Bound::Var(b)) => (b.index(), 2, 0),
            (Bound::Const(_), Bound::Const(_)) => (usize::MAX, 3, 0),
        });
        out.dedup();
        out
    }

    /// 種から作る制約のグラフ。近い変数への辺、遠い変数への辺、輪を作る後ろ向きの辺、多くの変数が出入りする共有の
    /// 変数、どの水準の上限と下限も持ち、宣言は重なる自分の変数を持つ。
    fn random_graph<T: Level>(seed: u64) -> (Bounds<T>, Vec<Vec<KindVar>>) {
        let mut rng = Seeded(seed);
        let n = 5 + rng.below(36);
        let mut lattice = lattice::<T>();
        let vars: Vec<KindVar> = (0..n).map(|_| lattice.fresh()).collect();
        let d = || Provenance::Declaration;
        let hub = rng.below(n);
        for _ in 0..n * (1 + rng.below(3)) {
            let a = rng.below(n);
            let b = match rng.below(10) {
                0 => hub,
                1..=5 => (a + 1 + rng.below(3)).min(n - 1),
                _ => rng.below(n),
            };
            let (a, b) = if rng.below(10) == 0 { (b, a) } else { (a, b) };
            if rng.below(8) == 0 {
                lattice.require(Bound::Var(vars[hub]), Bound::Var(vars[a]), d());
            }
            if a != b {
                lattice.require(Bound::Var(vars[a]), Bound::Var(vars[b]), d());
            }
        }
        for _ in 0..rng.below(n) {
            let level = T::ALL[rng.below(T::ALL.len())];
            let v = Bound::Var(vars[rng.below(n)]);
            if rng.below(2) == 0 {
                lattice.require(v, Bound::Const(level), d());
            } else {
                lattice.require(Bound::Const(level), v, d());
            }
        }
        let members = 1 + rng.below(4);
        let own = (0..members)
            .map(|_| (0..1 + rng.below(6)).map(|_| vars[rng.below(n)]).collect())
            .collect();
        (lattice, own)
    }

    #[test]
    fn the_residual_agrees_with_a_naive_walk_on_random_graphs() {
        fn check<T: Level>(salt: u64) {
            for seed in 0..1_500 {
                let (bounds, own) = random_graph::<T>(seed * 2 + salt);
                let graph = Graph::new(&bounds, own.clone());
                for (member, vars) in own.iter().enumerate() {
                    assert_eq!(
                        residual(&graph, member),
                        naive_residual(&bounds, vars),
                        "seed {seed}, member {member}"
                    );
                }
            }
        }
        check::<Linearity>(0);
        check::<Multiplicity>(1);
    }

    /// 制約をそのままたどって、`x`の下にある変数と、下に`top`があるかを求める。成分も刈り込みも使わない。
    fn naive_below<T: Level>(bounds: &Bounds<T>, x: Bound<T>, top: T) -> (Vec<bool>, bool) {
        let mut seen = vec![false; bounds.vars];
        let Bound::Var(v) = x else {
            return (seen, x == Bound::Const(top));
        };
        let mut top_below = false;
        seen[v.index()] = true;
        let mut work = vec![v.index()];
        while let Some(u) = work.pop() {
            for &(lower, upper) in &bounds.constraints {
                if upper != Bound::Var(KindVar::from_index(u)) {
                    continue;
                }
                match lower {
                    Bound::Var(l) if !seen[l.index()] => {
                        seen[l.index()] = true;
                        work.push(l.index());
                    }
                    Bound::Var(_) => {}
                    Bound::Const(c) => top_below |= c == top,
                }
            }
        }
        (seen, top_below)
    }

    /// 規則をそのまま書いた、宣言の残す持ち越しの制約(docs/spec/types.mdの「推論」)。持ち越しごとに両辺の下の自分の
    /// 変数と束の最大の定数を集め、両辺が定数の組を除き、組ごとに由来が最も早く、同じなら先の持ち越しを残す。
    fn naive_carries(
        carries: &[Carry],
        lin: &Bounds<Linearity>,
        mult: &Bounds<Multiplicity>,
        lin_own: &[KindVar],
        mult_own: &[KindVar],
    ) -> Vec<Carry> {
        fn sides<T: Level>(bounds: &Bounds<T>, x: Bound<T>, own: &[KindVar]) -> Vec<Bound<T>> {
            let (seen, top) = naive_below(bounds, x, T::TOP);
            let mut out: Vec<Bound<T>> = (0..own.len())
                .filter(|&shape| seen[own[shape].index()])
                .map(var)
                .collect();
            if top {
                out.push(Bound::Const(T::TOP));
            }
            out
        }
        type Pair = (Bound<Linearity>, Bound<Multiplicity>);
        let mut best: Vec<(Pair, usize)> = Vec::new();
        for (index, carry) in carries.iter().enumerate() {
            for &l in &sides(lin, carry.lin, lin_own) {
                for &m in &sides(mult, carry.mult, mult_own) {
                    if matches!((l, m), (Bound::Const(_), Bound::Const(_))) {
                        continue;
                    }
                    match best.iter_mut().find(|(pair, _)| *pair == (l, m)) {
                        Some(entry) => {
                            if earlier(&carry.origin, &carries[entry.1].origin) {
                                entry.1 = index;
                            }
                        }
                        None => best.push(((l, m), index)),
                    }
                }
            }
        }
        let mut out: Vec<Carry> = best
            .into_iter()
            .map(|((lin, mult), index)| Carry {
                lin,
                mult,
                origin: carries[index].origin.clone(),
            })
            .collect();
        out.sort_by_key(|carry| (bound_key(carry.lin), bound_key(carry.mult)));
        out
    }

    /// 乱数のグラフと持ち越しの上で、`CarryPairs`が規則をそのまま書いたものと同じ組と由来を出す。まとめた持ち越しでも、
    /// まとめない持ち越しでも確かめる。持ち越しは定数の辺、由来のないもの、位置の等しい由来を混ぜる。
    #[test]
    fn carry_pairs_agree_with_a_naive_walk_on_random_graphs() {
        for seed in 0..3_000u64 {
            let (lin, lin_own) = random_graph::<Linearity>(seed * 3 + 7);
            let (mult, mult_own) = random_graph::<Multiplicity>(seed * 5 + 11);
            // 両方の束で宣言の数をそろえる
            let members = lin_own.len();
            let mult_own: Vec<Vec<KindVar>> = (0..members)
                .map(|i| mult_own[i % mult_own.len()].clone())
                .collect();
            let mut rng = Seeded(seed ^ 0xdead_beef);
            let carries: Vec<Carry> = (0..rng.below(12))
                .map(|_| {
                    let lin = match rng.below(8) {
                        0 => Bound::Const(Linearity::Lin),
                        1 => Bound::Const(Linearity::Unr),
                        _ => Bound::Var(KindVar::from_index(rng.below(lin.vars))),
                    };
                    let mult = match rng.below(8) {
                        0 => Bound::Const(Multiplicity::Multi),
                        1 => Bound::Const(Multiplicity::Once),
                        _ => Bound::Var(KindVar::from_index(rng.below(mult.vars))),
                    };
                    let start = rng.below(5) as u32;
                    let origin = if rng.below(6) == 0 {
                        Provenance::Declaration
                    } else {
                        Provenance::at(KindOrigin {
                            span: at(start, start + 1),
                            reason: KindReason::Passed(format!("v{}", rng.below(100))),
                        })
                    };
                    Carry { lin, mult, origin }
                })
                .collect();
            let lin_graph = Graph::new(&lin, lin_own.clone());
            let mult_graph = Graph::new(&mult, mult_own.clone());
            let all: Vec<&Carry> = carries.iter().collect();
            let distinct = distinct_carries(&carries, &lin_graph, &mult_graph);
            let mut merged = CarryPairs::new(&distinct, &lin_graph, &mult_graph);
            let mut unmerged = CarryPairs::new(&all, &lin_graph, &mult_graph);
            for member in 0..members {
                let want =
                    naive_carries(&carries, &lin, &mult, &lin_own[member], &mult_own[member]);
                assert_eq!(
                    merged.of(&lin_graph, &mult_graph, member),
                    want,
                    "merged: seed {seed}, member {member}"
                );
                assert_eq!(
                    unmerged.of(&lin_graph, &mult_graph, member),
                    want,
                    "unmerged: seed {seed}, member {member}"
                );
            }
        }
    }

    /// 64個の宣言の環状の相互再帰。どの宣言の`μ`も1つの成分に入り、そこからjoinの変数`κ`を通って各宣言の`m`へ辺が
    /// 出る。`m`の上には、どの宣言のものでもない変数`p`がある。偶数番目の宣言の`p`は、上限のある共有の変数`c`の下にある。
    /// 3で割って1余る宣言の`m`に上限が、5の倍数の宣言の`κ`に下限がある。
    fn ring_of_64() -> (Graph<Linearity>, usize) {
        const N: usize = 64;
        let mut lattice = lattice::<Linearity>();
        let mus: Vec<KindVar> = (0..N).map(|_| lattice.fresh()).collect();
        let ms: Vec<KindVar> = (0..N).map(|_| lattice.fresh()).collect();
        let joins: Vec<KindVar> = (0..N).map(|_| lattice.fresh()).collect();
        let privates: Vec<KindVar> = (0..N).map(|_| lattice.fresh()).collect();
        let shared = lattice.fresh();
        let unr = Bound::Const(Linearity::Unr);
        let lin = Bound::Const(Linearity::Lin);
        for i in 0..N {
            let d = Provenance::Declaration;
            lattice.require(Bound::Var(mus[i]), Bound::Var(mus[(i + 1) % N]), d.clone());
            lattice.require(Bound::Var(mus[i]), Bound::Var(joins[i]), Provenance::Join);
            lattice.require(Bound::Var(joins[i]), Bound::Var(ms[i]), d.clone());
            lattice.require(Bound::Var(ms[i]), Bound::Var(privates[i]), d.clone());
            if i % 2 == 0 {
                lattice.require(Bound::Var(privates[i]), Bound::Var(shared), d.clone());
            }
            if i % 3 == 1 {
                lattice.require(Bound::Var(ms[i]), unr, d.clone());
            }
            if i % 5 == 0 {
                lattice.require(lin, Bound::Var(joins[i]), d);
            }
        }
        lattice.require(Bound::Var(shared), unr, Provenance::Declaration);
        (
            Graph::new(&lattice, (0..N).map(|i| vec![mus[i], ms[i]]).collect()),
            N,
        )
    }

    #[test]
    fn a_ring_of_64_members_gathers_bounds_through_the_other_members() {
        let (graph, n) = ring_of_64();
        let mu = Bound::Var(KindVar::from_index(0));
        let m = Bound::Var(KindVar::from_index(1));
        let unr = Bound::Const(Linearity::Unr);
        let lin = Bound::Const(Linearity::Lin);
        for member in 0..n {
            // `μ`の上限は、ほかの宣言の`m`と`p`の成分を通り抜けて集める。`m`の上限は自分の上限か、`p`の上の`c`から来て、
            // 下限は自分の`κ`から来る
            let mut expected = vec![(mu, m), (mu, unr)];
            if member % 2 == 0 || member % 3 == 1 {
                expected.push((m, unr));
            }
            if member % 5 == 0 {
                expected.push((lin, m));
            }
            assert_eq!(residual(&graph, member), expected, "member {member}");
        }
    }

    /// 1つの宣言の64個の自分の変数`k`が、それぞれの間の内側の変数`t`を通る鎖になる。`t`のいくつかは上限か下限を
    /// 持ち、どの`t`も、上限を持つ内側の変数`s`への脇の辺を持つ。
    fn chain_of_64() -> Graph<Linearity> {
        const N: usize = 64;
        let mut lattice = lattice::<Linearity>();
        let kept: Vec<KindVar> = (0..N).map(|_| lattice.fresh()).collect();
        let unr = Bound::Const(Linearity::Unr);
        let lin = Bound::Const(Linearity::Lin);
        for i in 0..N - 1 {
            let d = Provenance::Declaration;
            let t = lattice.fresh();
            let side = lattice.fresh();
            lattice.require(Bound::Var(kept[i]), Bound::Var(t), d.clone());
            lattice.require(Bound::Var(t), Bound::Var(kept[i + 1]), d.clone());
            lattice.require(Bound::Var(t), Bound::Var(side), d.clone());
            if i % 4 == 0 {
                lattice.require(Bound::Var(side), unr, d.clone());
            }
            if i % 7 == 0 {
                lattice.require(lin, Bound::Var(t), d);
            }
        }
        Graph::new(&lattice, vec![kept])
    }

    #[test]
    fn a_chain_of_64_kept_variables_keeps_each_link_and_its_bounds() {
        let graph = chain_of_64();
        let k = |index: usize| Bound::Var(KindVar::from_index(index));
        // 隣り合う`k`は`t`を通って並ぶ。`t`の上限は脇の`s`から下の`k`に、`t`の下限は上の`k`に付く
        let mut expected = Vec::new();
        for i in 0..63 {
            expected.push((k(i), k(i + 1)));
            if i % 4 == 0 {
                expected.push((k(i), Bound::Const(Linearity::Unr)));
            }
            if i > 0 && (i - 1) % 7 == 0 {
                expected.push((Bound::Const(Linearity::Lin), k(i)));
            }
        }
        assert_eq!(residual(&graph, 0), expected);
    }

    #[test]
    fn a_reference_within_the_scc_becomes_an_equation() {
        // f は自分の a を g に渡し、g は自分の b を2回使う。f の a にも g の b と同じ上限が付く
        let mut f = KindProblem::default();
        let a = f.lin.fresh();
        let passed = f.lin.fresh();
        f.lin
            .require(Bound::Var(a), Bound::Var(passed), Provenance::Declaration);
        f.own.lin = vec![a];
        f.instances.push(Instance {
            decl: function(1),
            lin: vec![passed],
            mult: vec![],
            origin: Provenance::Declaration,
        });
        let mut g = KindProblem::default();
        let b = g.lin.fresh();
        g.lin.require(
            Bound::Var(b),
            Bound::Const(Linearity::Unr),
            Provenance::Declaration,
        );
        g.own.lin = vec![b];
        let solution = solve_scc(
            &[(function(0), &f), (function(1), &g)],
            &FxHashMap::default(),
        );
        let unr = vec![(
            Bound::Var(KindVar::from_index(0)),
            Bound::Const(Linearity::Unr),
        )];
        assert_eq!(solution.schemes[0].lin, unr);
        assert_eq!(solution.schemes[1].lin, unr);
        assert!(solution.violated.is_empty());
    }

    #[test]
    fn a_reference_to_an_earlier_scc_copies_its_scheme() {
        let inner = KindOrigin {
            span: at(1, 2),
            reason: KindReason::CarriedAcross {
                value: CarriedValue::Local {
                    name: "x".to_string(),
                    binding: range(0, 1),
                },
                multi: None,
                call: CallKind::Call,
            },
        };
        let keep = KindScheme {
            lin: vec![(
                Bound::Var(KindVar::from_index(0)),
                Bound::Const(Linearity::Unr),
            )],
            mult: vec![],
            carries: vec![Carry {
                lin: Bound::Var(KindVar::from_index(0)),
                mult: Bound::Const(Multiplicity::Multi),
                origin: Provenance::at(inner),
            }],
            aux_lin: 0,
        };
        let mut f = KindProblem::default();
        let a = f.lin.fresh();
        let passed = f.lin.fresh();
        f.lin
            .require(Bound::Var(a), Bound::Var(passed), Provenance::Declaration);
        f.own.lin = vec![a];
        f.instances.push(Instance {
            decl: function(9),
            lin: vec![passed],
            mult: vec![],
            origin: Provenance::at(KindOrigin {
                span: at(5, 9),
                reason: KindReason::Passed("keep".to_string()),
            }),
        });
        let schemes = FxHashMap::from_iter([(function(9), keep)]);
        let solution = solve_scc(&[(function(0), &f)], &schemes);
        assert_eq!(
            solution.schemes[0],
            KindScheme {
                lin: vec![(
                    Bound::Var(KindVar::from_index(0)),
                    Bound::Const(Linearity::Unr),
                )],
                mult: vec![],
                carries: vec![Carry {
                    lin: Bound::Var(KindVar::from_index(0)),
                    mult: Bound::Const(Multiplicity::Multi),
                    origin: Provenance::at(KindOrigin {
                        span: at(5, 9),
                        reason: KindReason::CarriedThrough {
                            name: "keep".to_string(),
                            inner: Some(CarriedInner {
                                span: at(1, 2),
                                label: InnerLabel::Kept("x".to_string()),
                            }),
                        },
                    }),
                }],
                aux_lin: 0,
            }
        );
    }

    #[test]
    fn suppressed_violations_are_not_reported() {
        let mut problem = KindProblem::default();
        let x = problem.lin.fresh();
        problem.lin.require(
            Bound::Const(Linearity::Lin),
            Bound::Var(x),
            Provenance::Suppressed,
        );
        problem.lin.require(
            Bound::Var(x),
            Bound::Const(Linearity::Unr),
            Provenance::Suppressed,
        );
        let solution = solve_scc(&[(function(0), &problem)], &FxHashMap::default());
        assert!(solution.violated.is_empty());
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "has no origin")]
    fn an_unattributed_violation_is_a_bug() {
        let mut problem = KindProblem::default();
        let x = problem.lin.fresh();
        let span = at(0, 1);
        problem.lin.require(
            Bound::Const(Linearity::Lin),
            Bound::Var(x),
            Provenance::Unattributed(span),
        );
        problem.lin.require(
            Bound::Var(x),
            Bound::Const(Linearity::Unr),
            Provenance::Unattributed(span),
        );
        solve_scc(&[(function(0), &problem)], &FxHashMap::default());
    }

    #[test]
    fn the_fallback_for_an_unattributed_violation_points_at_its_range() {
        assert_eq!(
            unattributed_origin(at(3, 5)),
            KindOrigin {
                span: at(3, 5),
                reason: KindReason::Unified,
            }
        );
    }

    #[test]
    fn carries_of_one_pair_keep_the_earliest_origin() {
        let mut linearity = lattice::<Linearity>();
        let a = linearity.fresh();
        let mut multiplicity = lattice::<Multiplicity>();
        let e = multiplicity.fresh();
        let origin = |start, end| {
            Provenance::at(KindOrigin {
                span: at(start, end),
                reason: KindReason::Unified,
            })
        };
        let carries = [
            Carry {
                lin: Bound::Var(a),
                mult: Bound::Var(e),
                origin: origin(10, 11),
            },
            Carry {
                lin: Bound::Var(a),
                mult: Bound::Var(e),
                origin: Provenance::Declaration,
            },
            Carry {
                lin: Bound::Var(a),
                mult: Bound::Var(e),
                origin: origin(3, 4),
            },
        ];
        assert_eq!(
            carry_residual(
                &carries.iter().collect::<Vec<_>>(),
                &Graph::new(&linearity, vec![vec![a]]),
                &Graph::new(&multiplicity, vec![vec![e]]),
                0
            ),
            vec![Carry {
                lin: Bound::Var(a),
                mult: Bound::Var(e),
                origin: origin(3, 4),
            }]
        );
    }

    /// 同じ成分の変数`a`、`b`と、同じ多重度の変数`e`を持つ、1つのSCCの表。
    fn one_component() -> (
        Bounds<Linearity>,
        Bounds<Multiplicity>,
        [KindVar; 2],
        KindVar,
    ) {
        let mut linearity = lattice::<Linearity>();
        let a = linearity.fresh();
        let b = linearity.fresh();
        linearity.require(Bound::Var(a), Bound::Var(b), Provenance::Declaration);
        linearity.require(Bound::Var(b), Bound::Var(a), Provenance::Declaration);
        let mut multiplicity = lattice::<Multiplicity>();
        let e = multiplicity.fresh();
        (linearity, multiplicity, [a, b], e)
    }

    fn passed_at(name: &str, start: u32, end: u32) -> Provenance {
        Provenance::at(KindOrigin {
            span: at(start, end),
            reason: KindReason::Passed(name.to_string()),
        })
    }

    #[test]
    fn carries_with_the_same_components_are_merged_keeping_the_earliest_origin() {
        let (linearity, multiplicity, [a, b], e) = one_component();
        let carry = |var, origin| Carry {
            lin: Bound::Var(var),
            mult: Bound::Var(e),
            origin,
        };
        let carries = [
            carry(a, passed_at("f", 10, 12)),
            carry(b, passed_at("g", 3, 5)),
            carry(a, passed_at("h", 3, 5)),
        ];
        let distinct = distinct_carries(
            &carries,
            &Graph::new(&linearity, vec![vec![a]]),
            &Graph::new(&multiplicity, vec![vec![e]]),
        );
        assert_eq!(distinct.len(), 1);
        assert!(std::ptr::eq(distinct[0], &carries[1]));
    }

    #[test]
    fn merging_carries_does_not_change_the_residual() {
        let (linearity, multiplicity, [a, b], e) = one_component();
        let carry = |var, origin| Carry {
            lin: Bound::Var(var),
            mult: Bound::Var(e),
            origin,
        };
        let carries = [
            carry(a, passed_at("f", 10, 12)),
            carry(b, passed_at("g", 3, 5)),
            carry(a, passed_at("h", 3, 5)),
        ];
        let lin_graph = Graph::new(&linearity, vec![vec![a]]);
        let mult_graph = Graph::new(&multiplicity, vec![vec![e]]);
        let distinct = distinct_carries(&carries, &lin_graph, &mult_graph);
        let all: Vec<&Carry> = carries.iter().collect();
        assert_eq!(
            carry_residual(&distinct, &lin_graph, &mult_graph, 0),
            carry_residual(&all, &lin_graph, &mult_graph, 0)
        );
    }

    #[test]
    fn carries_of_a_ring_merge_into_one_per_pair_of_components() {
        const MEMBERS: usize = 64;
        let problems: Vec<KindProblem> = (0..MEMBERS)
            .map(|i| {
                let mut problem = KindProblem::default();
                let mu = problem.lin.fresh();
                let rho = problem.mult.fresh();
                let mu_next = problem.lin.fresh();
                let rho_next = problem.mult.fresh();
                problem.own = OwnVars {
                    lin: vec![mu],
                    mult: vec![rho],
                };
                problem.instances.push(Instance {
                    decl: function(((i + 1) % MEMBERS) as u32),
                    lin: vec![mu_next],
                    mult: vec![rho_next],
                    origin: Provenance::Declaration,
                });
                // 次のメンバーの変数と等しくなる写しを、自分の変数とも等しくする
                for (x, y) in [(mu, mu_next), (mu_next, mu)] {
                    problem
                        .lin
                        .require(Bound::Var(x), Bound::Var(y), Provenance::Declaration);
                }
                for (x, y) in [(rho, rho_next), (rho_next, rho)] {
                    problem
                        .mult
                        .require(Bound::Var(x), Bound::Var(y), Provenance::Declaration);
                }
                problem.carries.push(Carry {
                    lin: Bound::Var(mu),
                    mult: Bound::Var(rho),
                    origin: passed_at("f", 10 * i as u32, 10 * i as u32 + 1),
                });
                problem
            })
            .collect();
        let members: Vec<(ValueItem, &KindProblem)> = problems
            .iter()
            .enumerate()
            .map(|(i, problem)| (function(i as u32), problem))
            .collect();
        let merged = merge(&members, &FxHashMap::default());
        let lin_graph = Graph::new(
            &merged.lin,
            merged.own.iter().map(|own| own.lin.clone()).collect(),
        );
        let mult_graph = Graph::new(
            &merged.mult,
            merged.own.iter().map(|own| own.mult.clone()).collect(),
        );
        assert_eq!(merged.carries.len(), MEMBERS);
        let distinct = distinct_carries(&merged.carries, &lin_graph, &mult_graph);
        assert_eq!(distinct.len(), 1);
        assert!(std::ptr::eq(distinct[0], &merged.carries[0]));
    }
}
