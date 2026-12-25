//! 巻き戻しの地点 (docs/spec/lir.mdの「巻き戻しの地点」)。`Trusted`が関数ごとの巻き戻しの表をここで作り、
//! エンジンはそれを`Trusted`から読む。所有はverifierの所有の段の走査で求める。生きている変数がすべて所有されているとは
//! 限らず、借りたフィールドが呼び出しをまたぐことがあるためである (docs/spec/lir.mdの「所有を取る時点」)。走査を2つ
//! 持たないように、verifierの走査が地点ごとの所有を書き留める。

use eml_extern::CFunction;

use crate::liveset::{LiveSets, SetId};
use crate::{BlockId, LirFn, Prim, Program, Rhs, Stmt, StmtKind, VarId, VerifyError, verify};

/// 巻き戻しの地点。中断がこの命令の中を通ると、フレームは`node`から根までの鎖の節点が並べる参照とtokenを手放すか、
/// `landing`に着地する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnwindPoint {
    pub block: BlockId,
    /// `block.stmts` の添字。
    pub stmt: usize,
    /// 鎖の最初の節点の、`Unwinds.nodes`の添字。`None`なら何も手放さない。
    pub node: Option<u32>,
    /// `apply` の着地の印の変数。
    pub landing: Option<VarId>,
}

/// 鎖の節点。親の節点の鎖が手放すものに加えて手放すものを並べる。地点の鎖の並びを合わせると、その命令の直後に
/// 所有しているものにちょうどなる。命令が束縛する変数は、命令が戻らなければまだないので含まない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnwindNode {
    /// RCの対象の変数と、その参照の数。`VarId`の昇順で、数は1以上である。
    pub owned: Vec<(VarId, u32)>,
    /// tokenの変数。`VarId`の昇順である。tokenはRCの対象でないので`owned`に入れず、巻き戻しでは`drop_token`で
    /// 手放す (docs/spec/object-model.mdの「reuse」)。
    pub tokens: Vec<VarId>,
    /// 親の節点。いつも自分の添字より小さいので、鎖は根で終わる。
    pub parent: Option<u32>,
}

/// 関数の巻き戻しの表。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unwinds {
    /// 関数のエントリで所有しているRCの対象の引数と、その参照の数 (どれも1)。貸された引数は呼んだ側が持つので
    /// 入らない。エントリのフレームは借りたフィールドもtokenも着地も持たないので、これだけで巻き戻しの行になる。
    /// `VarId`の昇順である。
    pub entry: Vec<(VarId, u32)>,
    /// 地点の鎖の節点。親が子より前に並ぶ。作り方は`chains`にある。
    pub nodes: Vec<UnwindNode>,
    /// ブロックの順、文の順に並ぶ地点。
    pub points: Vec<UnwindPoint>,
}

impl Unwinds {
    /// 地点`point`の鎖が手放すもの全体。命令の直後に所有しているRCの対象の変数とその数、生きているtokenで、
    /// どちらも`VarId`の昇順である。1つの鎖の節点は同じ変数を2回並べない。
    pub fn released(&self, point: &UnwindPoint) -> (Vec<(VarId, u32)>, Vec<VarId>) {
        let mut owned = Vec::new();
        let mut tokens = Vec::new();
        let mut at = point.node;
        while let Some(index) = at {
            let node = &self.nodes[index as usize];
            owned.extend_from_slice(&node.owned);
            tokens.extend_from_slice(&node.tokens);
            at = node.parent;
        }
        owned.sort_unstable();
        tokens.sort_unstable();
        (owned, tokens)
    }
}

/// 表の順に並ぶ地点の所有の集合`leaves`から、鎖の節点と、地点ごとの最初の節点を作る。`is_token`はtokenの変数を
/// 見分ける。地点の上に釣り合った二分木を作り、木の節点の集合は2つの子の`meet`、つまりその下のどの地点にも同じ数で
/// ある変数とする。節点は親の集合にないものだけを並べ、何も並べない節点は飛ばす。親の集合は子の集合に同じ数で
/// 含まれるので、鎖の並びを合わせると葉の集合になる。地点がm個なら木の節点は2m−1個以下で、並びの長さの和は、
/// 最初の地点の集合と隣どうしの地点の差の大きさの和に、max(1, 2⌈log₂m⌉)を掛けたもので抑えられる
/// (docs/spec/lir.mdの「巻き戻しの地点」)。
pub(crate) fn chains(
    sets: &mut LiveSets,
    leaves: &[SetId],
    is_token: impl Fn(VarId) -> bool,
) -> (Vec<UnwindNode>, Vec<Option<u32>>) {
    // 木の節点の集合と親。葉が先に、親はその子より後に並ぶ
    let mut tree: Vec<(SetId, Option<usize>)> = leaves.iter().map(|&set| (set, None)).collect();
    let mut level: Vec<usize> = (0..leaves.len()).collect();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        for pair in level.chunks(2) {
            match *pair {
                [left, right] => {
                    let set = sets.meet(tree[left].0, tree[right].0);
                    let parent = tree.len();
                    tree.push((set, None));
                    tree[left].1 = Some(parent);
                    tree[right].1 = Some(parent);
                    next.push(parent);
                }
                // 余った節点は、上の段で親を得る
                [single] => next.push(single),
                _ => unreachable!("`chunks(2)` yields one or two nodes"),
            }
        }
        level = next;
    }
    // 後ろから回ると親が子より先に番号を得るので、親の番号は子より小さくなる。`target`は木の節点ごとの、鎖が
    // そこから始まる節点で、飛ばした節点は親のものを受け継ぐ
    let mut target: Vec<Option<u32>> = vec![None; tree.len()];
    let mut nodes = Vec::new();
    for index in (0..tree.len()).rev() {
        let (set, parent) = tree[index];
        let (delta, above) = match parent {
            Some(parent) => (sets.difference(set, tree[parent].0), target[parent]),
            None => (set, None),
        };
        if delta.is_empty() {
            target[index] = above;
            continue;
        }
        let (tokens, owned): (Vec<_>, Vec<_>) =
            sets.entries(delta).partition(|&(var, _)| is_token(var));
        target[index] =
            Some(u32::try_from(nodes.len()).expect("a function has fewer than 2^32 nodes"));
        nodes.push(UnwindNode {
            owned,
            tokens: tokens.into_iter().map(|(token, _)| token).collect(),
            parent: above,
        });
    }
    target.truncate(leaves.len());
    (nodes, target)
}

/// 関数ごとの巻き戻しの表。`FnIdx`の番号で引く。地点は、すべての関数の末尾でない呼び出し、末尾でない`apply`と
/// `clause`、`par`、`Pure`でないextern (誤りが`try_io`か`try_panic`まで巻き戻す)、`prim yield_abort`である。呼ばれる側が
/// 中断するかは問わない。関数を1つずつ確かめ、プログラム全体の規則は
/// 確かめない。所有の段で拒まれた関数は表の代わりにその誤りを返し、ほかの関数は表を返す。
/// `Trusted::unverified`が使う。プログラム全体を1回で求めるのは、検査の表 (関数ごとの要約) を作り直さないためである。
pub(crate) fn points(program: &Program) -> Vec<Result<Unwinds, VerifyError>> {
    verify::unwind_points(program)
}

/// プログラム全体を所有の段で確かめ、関数ごとの巻き戻しの表を`program.functions`の順に返す。
/// `eml_lir::verify`が拒むプログラムは、表の代わりにその誤りを返す。検査と表の記録は関数ごとに1回の走査で行う
/// (docs/spec/lir.mdの「verifier」)。
pub(crate) fn verified(program: &Program) -> Result<Vec<Unwinds>, VerifyError> {
    verify::verified(program)
}

/// 所有の段の走査が拒む関数の表。エントリの行は空で、巻き戻しの地点ごとに、何も手放さず文の着地の印を持つ行を
/// 持つ。中断がそういう関数のフレームを通っても、フレームは何も手放さない。これはいつも記憶の安全を守り、フレームが
/// 持っていたものは手放されずに残る (docs/spec/lir.mdの「巻き戻しの地点」)。
pub(crate) fn unowned(function: &LirFn, c: &[CFunction]) -> Unwinds {
    let mut points = Vec::new();
    for (index, block) in function.blocks.iter().enumerate() {
        for (at, stmt) in block.stmts.iter().enumerate() {
            if let Some((_, landing)) = point(stmt, c) {
                points.push(UnwindPoint {
                    block: BlockId(index as u32),
                    stmt: at,
                    node: None,
                    landing,
                });
            }
        }
    }
    Unwinds {
        entry: Vec::new(),
        nodes: Vec::new(),
        points,
    }
}

/// 文が巻き戻しの地点なら、文が束縛する変数と着地の印を返す。複数の値を返す呼び出しは、葉をすべて束縛する
/// (docs/spec/lir.mdの「巻き戻しの地点」)。
pub(crate) fn point<'a>(stmt: &'a Stmt, c: &[CFunction]) -> Option<(&'a [VarId], Option<VarId>)> {
    match &stmt.kind {
        StmtKind::Let { var, rhs } => {
            let (point, landing) = match rhs {
                Rhs::Call(call) => (true, call.prompt()),
                Rhs::Extern { ext, .. } => (ext.row(c).faults, None),
                Rhs::Prim(Prim::YieldAbort, _) => (true, None),
                _ => (false, None),
            };
            point.then_some((std::slice::from_ref(var), landing))
        }
        StmtKind::LetMany { vars, call } => Some((&vars[..], call.prompt())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// 種で決まる疑似乱数(xorshift)。テストを毎回同じ操作の列にする。
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// テストでは、5の倍数の変数をtokenとする。
    fn is_token(var: VarId) -> bool {
        var.0.is_multiple_of(5)
    }

    fn set_of(sets: &mut LiveSets, map: &BTreeMap<VarId, u32>) -> SetId {
        map.iter().fold(SetId::EMPTY, |set, (&var, &count)| {
            sets.put(set, var, count)
        })
    }

    /// 地点ごとの多重集合から鎖を作り、どの地点の鎖もその多重集合をtokenとそれ以外に分けたものにちょうどなること、
    /// 親が子より前にあること、空の節点がないことを確かめ、表を返す。
    fn checked(maps: &[BTreeMap<VarId, u32>]) -> Unwinds {
        let mut sets = LiveSets::default();
        let leaves: Vec<SetId> = maps.iter().map(|map| set_of(&mut sets, map)).collect();
        let (nodes, heads) = chains(&mut sets, &leaves, is_token);
        assert_eq!(heads.len(), maps.len());
        for (index, node) in nodes.iter().enumerate() {
            assert!(
                !node.owned.is_empty() || !node.tokens.is_empty(),
                "node {index} is empty"
            );
            if let Some(parent) = node.parent {
                assert!(
                    (parent as usize) < index,
                    "node {index} has parent {parent}"
                );
            }
            assert!(
                node.owned
                    .iter()
                    .all(|&(var, count)| !is_token(var) && count > 0)
            );
            assert!(node.tokens.iter().all(|&token| is_token(token)));
        }
        let unwinds = Unwinds {
            entry: Vec::new(),
            nodes,
            points: heads
                .into_iter()
                .enumerate()
                .map(|(stmt, node)| UnwindPoint {
                    block: BlockId(0),
                    stmt,
                    node,
                    landing: None,
                })
                .collect(),
        };
        for (point, map) in unwinds.points.iter().zip(maps) {
            let owned: Vec<(VarId, u32)> = map
                .iter()
                .filter(|&(&var, _)| !is_token(var))
                .map(|(&var, &count)| (var, count))
                .collect();
            let tokens: Vec<VarId> = map.keys().copied().filter(|&var| is_token(var)).collect();
            assert_eq!(
                unwinds.released(point),
                (owned, tokens),
                "point {}",
                point.stmt
            );
        }
        unwinds
    }

    fn listed(unwinds: &Unwinds) -> usize {
        unwinds
            .nodes
            .iter()
            .map(|node| node.owned.len() + node.tokens.len())
            .sum()
    }

    /// 変数`vars`を数1で持つ多重集合。
    fn plain(vars: impl IntoIterator<Item = u32>) -> BTreeMap<VarId, u32> {
        vars.into_iter().map(|var| (VarId(var), 1)).collect()
    }

    /// 地点がm個のとき、並びの長さの和が⌈log₂m⌉·m + mを越えないことを確かめる。
    fn within_log_bound(unwinds: &Unwinds) {
        let m = unwinds.points.len();
        let log = m.next_power_of_two().trailing_zeros() as usize;
        assert!(
            listed(unwinds) <= log * m + m,
            "{} entries for {m} points",
            listed(unwinds)
        );
    }

    #[test]
    fn seeded_chains_agree_with_the_points_sets() {
        let mut rng = Rng(0x51_7cc1_b727_220a);
        for round in 0..400 {
            let points = match round % 8 {
                0 => 0,
                1 => 1,
                2 => 2,
                3 => 3,
                _ => 1 + rng.below(48) as usize,
            };
            let mut maps: Vec<BTreeMap<VarId, u32>> = Vec::with_capacity(points);
            let mut map = BTreeMap::new();
            for _ in 0..points {
                // 前の地点の集合を少し変えて、隣どうしが変数を分け合う列を作る。ときどき空にする
                match rng.below(10) {
                    0 => map.clear(),
                    _ => {
                        for _ in 0..rng.below(4) {
                            let var = VarId(rng.below(40) as u32);
                            match rng.below(3) {
                                0 => {
                                    map.remove(&var);
                                }
                                _ if is_token(var) => {
                                    map.insert(var, 1);
                                }
                                _ => {
                                    map.insert(var, 1 + rng.below(3) as u32);
                                }
                            }
                        }
                    }
                }
                maps.push(map.clone());
            }
            checked(&maps);
        }
    }

    #[test]
    fn no_points_and_empty_points_have_no_nodes() {
        assert_eq!(checked(&[]).nodes, []);
        let unwinds = checked(&[BTreeMap::new(), BTreeMap::new(), BTreeMap::new()]);
        assert_eq!(unwinds.nodes, []);
        assert!(unwinds.points.iter().all(|point| point.node.is_none()));
    }

    #[test]
    fn a_single_point_lists_its_set_in_one_root() {
        let unwinds = checked(&[plain([1, 5, 7])]);
        assert_eq!(
            unwinds.nodes,
            [UnwindNode {
                owned: vec![(VarId(1), 1), (VarId(7), 1)],
                tokens: vec![VarId(5)],
                parent: None,
            }]
        );
    }

    /// 地点ごとに数の違う変数は、数の等しい地点の続きにだけ共有され、ほかの地点では葉の節点が数ごと並べる。
    #[test]
    fn a_count_that_differs_between_neighbours_stays_in_the_leaves() {
        let mut dup = plain([1, 2]);
        dup.insert(VarId(3), 2);
        let unwinds = checked(&[plain([1, 2, 3]), dup.clone(), plain([1, 2, 3]), dup]);
        let root = &unwinds.nodes[0];
        assert_eq!(root.owned, [(VarId(1), 1), (VarId(2), 1)]);
        assert!(unwinds.nodes[1..].iter().all(|node| node.owned.len() == 1));
    }

    #[test]
    fn a_shared_token_lies_in_a_shared_node() {
        let unwinds = checked(&[plain([5, 1]), plain([5, 2]), plain([5, 3]), plain([5, 4])]);
        assert_eq!(unwinds.nodes[0].tokens, [VarId(5)]);
        assert_eq!(unwinds.nodes[0].owned, []);
        assert_eq!(listed(&unwinds), 5);
    }

    /// n個の値を順に束縛し、それから地点ごとに1つずつ手放さずに持つ形。集合は前の地点の集合を含む。
    #[test]
    fn a_growing_prefix_stays_within_the_log_bound() {
        let maps: Vec<_> = (0..1024).map(|k| plain(1..=k)).collect();
        within_log_bound(&checked(&maps));
    }

    /// 地点kが、後の値と、その地点だけの値を持つ形。集合は隣のどちらとも包む関係にない。
    #[test]
    fn a_fifo_of_consumed_values_stays_within_the_log_bound() {
        let n = 1024;
        let maps: Vec<_> = (0..n).map(|k| plain((k + 1..n).chain([n + k]))).collect();
        within_log_bound(&checked(&maps));
    }

    /// 地点kで、前の値`x_j`(j > k)と作った値`r_j`(j < k)を持つ形。1つ入って1つ出る。
    #[test]
    fn a_one_in_one_out_conversion_stays_within_the_log_bound() {
        let n = 1024;
        let maps: Vec<_> = (0..n).map(|k| plain((k + 1..n).chain(n..n + k))).collect();
        within_log_bound(&checked(&maps));
    }

    #[test]
    fn a_sliding_window_stays_within_the_log_bound() {
        let maps: Vec<_> = (0..1024).map(|k| plain(k..k + 64)).collect();
        within_log_bound(&checked(&maps));
    }
}
