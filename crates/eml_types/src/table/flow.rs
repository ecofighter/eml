//! 呼び出し先のrowが今のrowに含まれるという制約を、読みながら解く (docs/spec/types.mdの「呼び出しの包含を解く」)。1つの
//! 手順は、どの解にも必要なことだけをする。足りないラベルを今のrowの開いた末尾に足し、対になったラベルの型引数を等しく
//! する。呼び出し先の末尾が束縛されたら、もう一度見る (`wake`)。本体を読み終えた後には、型引数のないラベルを運ぶために
//! (`run_deferred`)、次に、シグネチャのrow変数で終えるために (`end_rows`) もう一度見る。
//!
//! 終わる理由。末尾は1度だけ束縛される。足した後のrowの1つのエフェクトのラベルは、そのときまでに書いたラベルの数
//! (`Inclusions::labels`) を超えない。型の節点は作らないので、型の組を結ぶのは節点の数より少ない。成り立たない包含は
//! もう見ない。

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::*;

/// 「`from`が`to`に含まれる」という制約。`call`は、呼ぶ側が付けた番号である。
#[derive(Clone)]
pub(super) struct Edge {
    pub(super) from: Row,
    pub(super) to: Row,
    pub(super) origin: Provenance,
    /// 呼び出しの包含なら、呼ぶ側の付けた番号。
    pub(super) call: Option<u32>,
    /// 呼び出し先の末尾が束縛されるたびに、ラベルを見るか。許しだけの関係は見ない。
    labels: bool,
    /// 成り立たないと分かった包含。ラベルはもう見ない。
    pub(super) failed: bool,
    /// 失敗した公開の呼び出しの関係。許しも流さない。
    pub(super) dropped: bool,
}

/// 積んだ後で成り立たないと分かった包含。
pub(crate) struct LateFailure {
    pub call: u32,
    pub error: UnifyError,
}

#[derive(Default)]
pub(super) struct Inclusions {
    pub(super) all: Vec<Edge>,
    /// 呼び出し先の末尾が束縛された包含。呼び出し先の成分から順に見る。
    queue: BinaryHeap<Reverse<(u32, u32)>>,
    /// 本体を読み終えた後の、包含ごとの成分の順。
    ranks: Option<Vec<u32>>,
    /// ラベルが出そろい、rowの末尾を決めているか。
    ending: bool,
    /// 書いたrowごとの、1つのエフェクトのラベルの数の最大の和。有限の解では、どのrowの1つのエフェクトのラベルも、書いた
    /// ラベルの写しなので、これを超えない。
    labels: Cell<usize>,
    late: Vec<LateFailure>,
}

impl Table<'_> {
    pub(super) fn count_labels<T>(&self, row: &EffectRow<Ty, T>) {
        let labels = &self.inclusions.labels;
        labels.set(labels.get() + row.effects().repeat());
    }

    /// 変数を束縛した後に呼び、その変数を待つ包含を並べる。
    pub(super) fn wake(&mut self, var: RowVar) {
        let mut waiting = std::mem::take(&mut self.row_vars[var.0 as usize].waiting);
        if waiting.is_empty() {
            return;
        }
        let bound = self.row_vars[var.0 as usize].binding.as_ref();
        let bound = bound.expect("a bound variable wakes");
        // 型引数のないラベルは型を決めないので、1つずつ運ばずに、読み終えてからまとめて運ぶ
        if self.inclusions.ranks.is_none()
            && bound.args().is_empty()
            && let Tail::Var(end) = bound.tail
            && !self.is_rigid_row(end)
            && self.row_vars[end.0 as usize].binding.is_none()
        {
            // 短いほうを写すので、どの包含も、全体で対数の回数しか写さない
            let end = &mut self.row_vars[end.0 as usize].waiting;
            if end.len() < waiting.len() {
                std::mem::swap(end, &mut waiting);
            }
            end.extend(waiting);
            return;
        }
        for at in waiting {
            self.enqueue(at);
        }
    }

    fn enqueue(&mut self, at: u32) {
        let ranks = &self.inclusions.ranks;
        let rank = (ranks.as_ref()).map_or(0, |ranks| ranks.get(at as usize).copied().unwrap_or(0));
        self.inclusions.queue.push(Reverse((rank, at)));
    }

    /// 本体を読み終えた後で、`wake`が残したラベルを、呼び出し先の成分から順に運ぶ。残した包含を覚えず、末尾を束縛した包含
    /// をどれも1度ずつ見る。足りているものは何も決めない。
    pub fn run_deferred(&mut self) {
        let mut ends: FxHashMap<RowVar, usize> = FxHashMap::default();
        let mut edges: Vec<Vec<usize>> = Vec::new();
        let mut node = |end: Tail, edges: &mut Vec<Vec<usize>>| match end {
            Tail::Var(end) => Some(*ends.entry(end).or_insert_with(|| {
                edges.push(Vec::new());
                edges.len() - 1
            })),
            Tail::Closed | Tail::Error => None,
        };
        let (mut callees, mut bound) = (Vec::new(), Vec::new());
        for (at, inclusion) in self.inclusions.all.iter().enumerate() {
            if !inclusion.labels {
                callees.push(None);
                continue;
            }
            let end = self.resolved_tail(&inclusion.from);
            if end != inclusion.from.tail {
                bound.push(at as u32);
            }
            let from = node(end, &mut edges);
            let to = node(self.resolved_tail(&inclusion.to), &mut edges);
            if let (Some(from), Some(to)) = (from, to) {
                edges[to].push(from);
            }
            callees.push(from);
        }
        let mut rank = vec![0; edges.len()];
        for (at, members) in crate::kind::graph::components(&edges).iter().enumerate() {
            members.iter().for_each(|&member| rank[member] = at as u32);
        }
        let ranks = callees.iter().map(|from| from.map_or(0, |from| rank[from]));
        self.inclusions.ranks = Some(ranks.collect());
        for at in bound {
            self.enqueue(at);
        }
        self.run_inclusions();
    }

    /// 呼び出し先のrow`from`を今のrow`to`に含める。後で成り立たないと分かるかもしれない包含は、番号`call`を持つ。
    pub fn include(&mut self, from: &Row, to: &Row, call: Option<u32>) -> Result<(), UnifyError> {
        debug_assert!(
            self.permits_settled(),
            "permissions of the last call still to settle"
        );
        self.asked += 1;
        // 閉じた小さいrowを持つ呼び出しがほとんどなので、何も決めない包含をここで終える
        if from.tail == Tail::Closed
            && from.args().is_empty()
            && self.context.covers(to.effects(), from.effects())
        {
            return Ok(());
        }
        self.count_labels(from);
        self.count_labels(to);
        let waits = call.is_some() && matches!(from.tail, Tail::Var(_));
        let edge = self.edge(from, to, call, waits);
        // 許しを先に流す。型引数が合わなければ、その関係に着いた許しまで、この呼び出しに足りないと言ってしまう
        let permits = self.relate(from, to, false, Some(edge));
        let labels = self.visit(from, to, waits.then_some(edge));
        let included = self.both(labels, permits);
        self.settle(included)
    }

    pub(super) fn edge(&mut self, from: &Row, to: &Row, call: Option<u32>, labels: bool) -> u32 {
        self.inclusions.all.push(Edge {
            from: from.clone(),
            to: to.clone(),
            origin: self.kind_origin.clone(),
            call,
            labels,
            failed: false,
            dropped: false,
        });
        self.inclusions.all.len() as u32 - 1
    }

    /// 包含を1度見る。末尾の決まったrowに足りないものは後で増えないので、すぐに誤りにする。
    fn visit(&mut self, from: &Row, to: &Row, at: Option<u32>) -> Result<(), UnifyError> {
        let (left, right) = (self.expand(from), self.expand(to));
        // 型引数を合わせる間にも末尾は束縛されるので、読んだ末尾を先に待つ
        if let (Tail::Var(end), Some(at)) = (left.tail, at)
            && !self.is_rigid_row(end)
        {
            self.row_vars[end.0 as usize].waiting.push(at);
        }
        let pairs = self.pairs(&left, &right);
        let missing = self.only_handled(&left, &right);
        if !missing.effects().is_empty() {
            match right.tail {
                Tail::Error => {}
                Tail::Var(end) if !self.is_rigid_row(end) => {
                    // 末尾を共有すれば、足すたびに呼び出し先も伸びる
                    if left.tail == right.tail
                        || left.effects().repeat() > self.inclusions.labels.get()
                    {
                        return Err(UnifyError::Grows(missing.effects().clone()));
                    }
                    self.extend(end, missing)?;
                }
                Tail::Var(_) | Tail::Closed => return Err(row::missing(&missing)),
            }
        }
        // 束縛した後で型引数を合わせる。型引数は今のrowの末尾の変数を含むことがある
        self.unify_label_args(pairs)?;
        let Tail::Var(rigid) = left.tail else {
            return Ok(());
        };
        if !self.is_rigid_row(rigid) {
            return Ok(());
        }
        match self.resolved_tail(to) {
            Tail::Error => Ok(()),
            Tail::Var(end) if end == rigid => Ok(()),
            Tail::Var(end) if !self.is_rigid_row(end) => {
                if self.inclusions.ending {
                    self.bind_row(end, Row::end(Tail::Var(rigid)))?;
                }
                Ok(())
            }
            Tail::Var(_) | Tail::Closed => {
                let name = self.row_name(rigid).to_string();
                Err(UnifyError::MissingRowVar(name))
            }
        }
    }

    /// 開いた末尾`end`にラベルを足す。自分を含むrowになれば、末尾を閉路のパスが切った閉路と同じく`Error`にして、誤りを
    /// 重ねない。
    fn extend(&mut self, end: RowVar, labels: Labels) -> Result<(), UnifyError> {
        let rest = Tail::Var(self.fresh_row_var());
        if let Err(error) = self.bind_row(end, labels.with_tail(rest)) {
            let cut = self.bind_row(end, Row::error());
            debug_assert!(cut.is_ok(), "a free row variable takes an error tail");
            return Err(error);
        }
        Ok(())
    }

    /// 起きた包含を、なくなるまで見る。公開の呼び出しの終わりに動く。
    pub(super) fn run_inclusions(&mut self) {
        if self.inclusions.queue.is_empty() {
            return;
        }
        // 新しい末尾は、束縛の走査が、足した先の変数の深さまで下げる
        let level = std::mem::replace(&mut self.level, u32::MAX);
        while let Some(Reverse((_, at))) = self.inclusions.queue.pop() {
            let inclusion = &self.inclusions.all[at as usize];
            if inclusion.failed {
                continue;
            }
            let (from, to) = (inclusion.from.clone(), inclusion.to.clone());
            let previous = self.set_kind_origin(inclusion.origin.clone());
            let visited = self.visit(&from, &to, Some(at));
            self.keep_or_undo(visited.is_ok());
            self.set_kind_origin(previous);
            if let Err(error) = visited {
                self.fail_late(at, error);
            }
        }
        self.level = level;
    }

    fn fail_late(&mut self, at: u32, error: UnifyError) {
        let inclusion = &mut self.inclusions.all[at as usize];
        inclusion.failed = true;
        let call = inclusion.call.expect("a call waits");
        self.inclusions.late.push(LateFailure { call, error });
    }

    /// 後から流れた許しが、呼び出し`call`のrowに足りない。
    pub(super) fn refuse_late(&mut self, call: u32, effects: EffectSet) {
        let error = UnifyError::MissingEffects(effects);
        self.inclusions.late.push(LateFailure { call, error });
    }

    pub fn late_failures(&mut self) -> Vec<LateFailure> {
        let mut late = std::mem::take(&mut self.inclusions.late);
        late.sort_by_key(|failure| failure.call);
        late
    }

    /// ラベルが出そろった後で、呼び出し先がシグネチャのrow変数で終わる包含に沿って、開いた末尾をその変数で終える。
    pub fn end_rows(&mut self) {
        self.inclusions.ending = true;
        for at in 0..self.inclusions.all.len() {
            let edge = &self.inclusions.all[at];
            if !edge.labels {
                continue;
            }
            let end = self.resolved_tail(&edge.from);
            if matches!(end, Tail::Var(end) if self.is_rigid_row(end)) {
                self.enqueue(at as u32);
            }
        }
        self.run_inclusions();
    }

    /// 伸びないrowの末尾か。
    fn fixed_end(&self, end: Tail) -> bool {
        match end {
            Tail::Closed => true,
            Tail::Var(end) => self.is_rigid_row(end),
            Tail::Error => false,
        }
    }

    /// 伸びないrowが許すものの数。含まれるrowのほうが小さい。
    fn row_size(&self, row: &Row) -> usize {
        let open = usize::from(self.resolved_tail(row) != Tail::Closed);
        self.only_handled(&self.expand(row), &Row::error())
            .effects()
            .len()
            + self.permitted(row).effects().len()
            + open
    }

    /// 何も求められなかった末尾を、ほかのエフェクトがないとして閉じる。見るのは、呼び出し先のrowと、本体のどこかの今の
    /// row`ambients`である。`keep`は閉じない。
    pub fn close_rows(&mut self, ambients: &[Row], keep: &FxHashSet<RowVar>) {
        for at in 0..self.inclusions.all.len() {
            let edge = &self.inclusions.all[at];
            if edge.labels {
                let origin = edge.origin.clone();
                self.close_end(&edge.from.clone(), origin, keep);
            }
        }
        for ambient in ambients {
            self.close_end(ambient, Provenance::Given, keep);
        }
        self.run_inclusions();
    }

    fn close_end(&mut self, row: &Row, origin: Provenance, keep: &FxHashSet<RowVar>) {
        if let Tail::Var(end) = self.resolved_tail(row)
            && !self.is_rigid_row(end)
            && !keep.contains(&end)
        {
            let previous = self.set_kind_origin(origin);
            self.close_row(end);
            self.set_kind_origin(previous);
        }
    }

    /// `:type`で閉じずに残すrow変数。問い合わせた型`query`に届く末尾と、それを呼ぶ所のrowの末尾を、外側へたどって集め、
    /// そうした呼び出しの2つのrowを等しくする (docs/spec/types.mdの「REPL の入力」)。伸びないrowの中で呼ぶ末尾は、その
    /// うち一番小さいrowとだけ等しくする。今のrowと共有する末尾で、今のrowが呼び出し先より多くラベルを持つものは残さな
    /// い。
    pub fn keep_open(&mut self, query: &[Ty]) -> FxHashSet<RowVar> {
        loop {
            let (_, mut work) = self.unsolved(query.iter().copied());
            if work.is_empty() {
                return FxHashSet::default();
            }
            let mut closing: FxHashSet<RowVar> = FxHashSet::default();
            let mut outward: FxHashMap<RowVar, Vec<(usize, Tail)>> = FxHashMap::default();
            for (at, inclusion) in self.inclusions.all.iter().enumerate() {
                let (from, to) = (&inclusion.from, &inclusion.to);
                let ends = (self.resolved_tail(from), self.resolved_tail(to));
                let Tail::Var(end) = ends.0 else { continue };
                if inclusion.failed || !inclusion.labels {
                    continue;
                }
                if ends.0 != ends.1 {
                    outward.entry(end).or_default().push((at, ends.1));
                } else if !(self.only_handled(&self.expand(to), &self.expand(from)))
                    .effects()
                    .is_empty()
                {
                    closing.insert(end);
                }
            }
            let mut keep: FxHashSet<RowVar> = FxHashSet::default();
            let (mut fixed, mut open) = (Vec::new(), Vec::new());
            while let Some(end) = work.pop() {
                if closing.contains(&end) || self.is_rigid_row(end) || !keep.insert(end) {
                    continue;
                }
                let arounds = outward.get(&end).into_iter().flatten();
                // 大きいrowと等しくすると、小さいrowに入らない
                if let Some(at) = (arounds.clone())
                    .filter(|(_, around)| self.fixed_end(*around))
                    .map(|&(at, _)| at)
                    .min_by_key(|&at| (self.row_size(&self.inclusions.all[at].to), at))
                {
                    fixed.push(at);
                    continue;
                }
                for &(at, around) in arounds {
                    open.push(at);
                    work.extend(match around {
                        Tail::Var(around) => Some(around),
                        Tail::Closed | Tail::Error => None,
                    });
                }
            }
            // 伸びないrowと等しくした末尾は決まるので、ほかの所と等しくするかは、もう一度見て決める
            let mut equal = if fixed.is_empty() { open } else { fixed };
            if equal.is_empty() {
                return keep;
            }
            equal.sort_unstable();
            for at in equal {
                let inclusion = self.inclusions.all[at].clone();
                let previous = self.set_kind_origin(inclusion.origin);
                let unified = self.unify_row(&inclusion.from, &inclusion.to);
                self.set_kind_origin(previous);
                if let Err(error) = unified {
                    self.fail_late(at as u32, error);
                }
            }
        }
    }
}
