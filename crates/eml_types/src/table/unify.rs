//! 単一化。Rustのスタックを使わず、明示の仕事の列(`Task`)を回すスタック機械である。複合の型(型構成子、タプル、
//! 関数型)の節点は類(union-find)にまとめ、2つの節点の組は子を積む前に同じ類に結ぶ(Huetの方法)。同じ類の組は
//! もう見ない。
//!
//! 類が記録するのは等式だけである。`Error`が違いを吸う仕事は、2つの側を等しくしないまま成功する。型の`Error`の腕が
//! ほかの頭と合うとき、rowの末尾の`Error`の腕、`escape_checked`が定数を消した束縛の3つである。こうした一致は推移
//! しない。`T(Error) ~ T(Int)`と`T(Error) ~ T(String)`から、`T(Int) ~ T(String)`が成功してはならない。そこで機械は、
//! 広げた組をどれも子の後に`Close`で閉じる。下にこうした仕事があった組は、自分の結びと下でした結びを解き、それらの
//! 組を`Table::settled`にそのまま覚える。
//!
//! 1. どのグラフでも終わる。開いている組は結んだままなので、1本の道の上では広げるたびに類が1つ減る。解く結びは
//!    1度しか解かない。経路の圧縮をしない大きさ順の結びでは`find`が節点の数の対数の手間なので、残る結びの手間は
//!    表の一生でO(E log N)である。`Error`越しに合う組の手間は、違う組ごとに1回の歩きである。失敗した呼び出しは
//!    結びを残さないので、同じ大きな組の失敗する単一化は、頭の衝突でなければ、そのたびに歩き直す(5.)
//! 2. `Close`の後まで残る結びは等式である。下のどの仕事も2つの側を等しくしたので、2つの節点は`Error`を葉とする
//!    双模倣であり、後の束縛は両方を同じに変える。閉路のない表では、飛ばしが開いている組の結びに頼ることはない。
//!    開いている組の節点は、その下で比べる子より高いからである。先送りした束ねが閉路を残している間は、飛ばしが
//!    開いている組の結びに頼りうる。それで変わるのは閉路を持つ本体の診断だけで、その本体は必ずE2005を得る
//!    (`table/level.rs`)
//! 3. `settled`の組は、もう一度歩いても何もしない。等しい位置は等しいままで、`Error`は相手の側が何になっても吸う
//!    からである。下に定数を消した束縛がある組は、その実行の終わりまでしか飛ばさない。2度目の歩きは、消したときに
//!    開いたまま残った末尾を束ねるからである
//! 4. 失敗した呼び出しは何も結ばない。結んだ組を`trail`に積み、公開の呼び出しが`Err`で終わるときに積んだ順の逆に
//!    戻すためである。そのため、同じ型の後の単一化は、類がなかったときと同じ所で失敗する
//! 5. 頭の衝突で失敗した呼び出しは、開いていた組を`Table::clashes`に覚える。後の単一化が同じ向きのその組に
//!    出会うと、歩かずに失敗する。覚えるのは、開いてから、歩き直すと違うことをする出来事が組の下になかった組
//!    だけである。出来事は2つある。束縛は定数を消した跡を持ちうるので、歩き直すと、開いたまま残った末尾を束ねうる。
//!    `scrubbed`による飛ばしはこの実行の間だけのもので、後の呼び出しはその組を歩き直す。どちらもなければ、組の下の
//!    残りの歩きは、類の結び(失敗で戻す)と、終わった組の歩き直し(束縛は残るので何も束縛しない)と、同じKindの
//!    制約を足すことだけである。解決した2つの複合の節点の頭は変わらず、組から衝突までの道は戻さない束縛を通るので、
//!    覚えた組はいつまでも衝突し、歩き直したときと同じ誤りで失敗する。閉路のない表ではそうである。閉路のある表
//!    では、組の下の節点が開いている祖先の結びで飛ばされていることがあり、別の所から当たった組を歩き直すと、その
//!    祖先の別の子で先に失敗しうる。それで変わるのは2.と同じく閉路を持つ本体の診断だけで、その本体は必ずE2005を
//!    得る。同じ深い組の失敗する単一化を繰り返すと、覚えた組に当たった呼び出しは組1つの手間で済む。衝突の前に
//!    束縛がなければ、2度目から当たる。rowの末尾はラベルの型引数より先に束ねるので、末尾を束ねた呼び出しが型引数で
//!    衝突すると、そのrowを含む組は覚えない。次に失敗する呼び出しでは末尾がもう束ねてあるので、そこで覚える。
//!    無限の型、rowの誤り、矢印の線形性の違いは覚えない。逆の向きの組は引かない。ラベルは左のrowの順で対にする
//!    ので、向きによって最初に衝突するラベルが違いうる。閉路のパスが束縛を切ったときは捨てる
//!
//! `unify`は対称な等式であり、`flow_into`は`expected`の写しを作ってそれと単一化するので、`expected`そのものとは
//! 結ばない(docs/implementation/architecture.mdの「`eml_types`の内部」)。

use rustc_hash::FxHashSet;

use super::level::Member;
use super::*;

/// 単一化の機械の仕事。`Lin`は、子を順に単一化する間にする仕事である。子の仕事は、する順の逆に積む。rowの末尾を
/// 合わせるのは独立した仕事にせず、`Rows`の中で済ませる(`Table::unify_rows`)。
enum Task {
    Types(Ty, Ty),
    Lin(ArrowLin, ArrowLin),
    Rows(Row, Row),
    /// 同じエフェクトのラベルの組の型引数に入る。誤りは一番外の組の`EffectArgs`にする。
    EnterLabel(Label, Label),
    LeaveLabel,
    /// 一番内側の開いている組の子を、すべて単一化し終えた。
    Close,
}

/// 成功した仕事が2つの側をどう合わせたか。順は弱いほうが後で、組は下の仕事の最も弱いものを持つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Meet {
    /// 2つの側を等しくした。
    Equal,
    /// `Error`が違いを吸った。
    Absorbed,
    /// 束縛が範囲の外へ出る定数を消した(`escape_checked`)。
    Scrubbed,
}

/// 広げて、まだ閉じていない組。`mark`は、組が自分を結ぶ前の`trail`の長さで、`labels_len`は、組を開いたときに
/// 入っていたラベルの組の数、`stamp`は、組を開いたときの`Run::stamp`である。
struct Open {
    a: Ty,
    b: Ty,
    mark: usize,
    labels_len: usize,
    stamp: u64,
    meet: Meet,
}

/// 1回の機械の実行の状態。`labels`は今入っているラベルの組で、一番外が先頭である。`scrubbed`は、下に定数を消した
/// 束縛があって閉じた組で、この実行の間だけ飛ばす。`skips`は、`scrubbed`で飛ばした回数である。
struct Run {
    tasks: Vec<Task>,
    labels: Vec<(Label, Label)>,
    open: Vec<Open>,
    scrubbed: FxHashSet<(Ty, Ty)>,
    skips: u64,
}

impl Run {
    /// 後の呼び出しが歩き直すと違うことをする出来事の数。束縛と、この実行の間だけの飛ばしである。組を開いてから
    /// これが変わらなければ、組の下で歩き直しても何も変わらない。
    fn stamp(&self, binds: u64) -> u64 {
        binds + self.skips
    }
}

/// 結んだ組と、ほかの根の下に掛けた根。
pub(super) struct United {
    root: u32,
    a: Ty,
    b: Ty,
}

/// 複合の型の節点の類。`Ty`で引く配列で、まだ触れていない節点は大きさ1の自分の類である。経路の圧縮をしないのは、
/// 結びを`trail`だけで戻せるようにするためである。
#[derive(Default)]
pub(super) struct Classes {
    pub(super) parent: Vec<u32>,
    pub(super) size: Vec<u32>,
    /// この公開の呼び出しでした結び。
    pub(super) trail: Vec<United>,
}

impl Classes {
    pub(super) fn find(&self, ty: Ty) -> u32 {
        let mut node = ty.0;
        while let Some(&parent) = self.parent.get(node as usize)
            && parent != node
        {
            node = parent;
        }
        node
    }

    /// 2つの複合の節点の組を飛ばせるならその合わせ方を返す。飛ばせなければ、組を開いて結び、`Close`を積んで`None`を
    /// 返す。呼び手はその上に子の仕事を積む。
    fn open(
        &mut self,
        a: Ty,
        b: Ty,
        settled: &FxHashSet<(Ty, Ty)>,
        binds: u64,
        run: &mut Run,
    ) -> Option<Meet> {
        let has = |set: &FxHashSet<(Ty, Ty)>| {
            !set.is_empty() && (set.contains(&(a, b)) || set.contains(&(b, a)))
        };
        if self.find(a) == self.find(b) {
            return Some(Meet::Equal);
        }
        if has(settled) {
            return Some(Meet::Absorbed);
        }
        if has(&run.scrubbed) {
            run.skips += 1;
            return Some(Meet::Scrubbed);
        }
        run.open.push(Open {
            a,
            b,
            mark: self.trail.len(),
            labels_len: run.labels.len(),
            stamp: run.stamp(binds),
            meet: Meet::Equal,
        });
        self.unite(a, b);
        run.tasks.push(Task::Close);
        None
    }

    /// 小さい類の根を大きい類の根の下に掛ける。
    fn unite(&mut self, a: Ty, b: Ty) {
        let (x, y) = (self.find(a), self.find(b));
        let needed = x.max(y) as usize + 1;
        while self.parent.len() < needed {
            self.parent.push(self.parent.len() as u32);
            self.size.push(1);
        }
        let (small, large) = if self.size[x as usize] < self.size[y as usize] {
            (x, y)
        } else {
            (y, x)
        };
        self.parent[small as usize] = large;
        self.size[large as usize] += self.size[small as usize];
        self.trail.push(United { root: small, a, b });
    }

    /// 最後の結びを解き、その組を返す。
    fn undo(&mut self) -> Option<(Ty, Ty)> {
        let United { root, a, b } = self.trail.pop()?;
        let parent = self.parent[root as usize];
        self.size[parent as usize] -= self.size[root as usize];
        self.parent[root as usize] = root;
        Some((a, b))
    }

    /// すべての類を初めの状態に戻す。閉路のパスが束縛を切った後に使う。
    pub(super) fn reset(&mut self) {
        debug_assert!(self.trail.is_empty(), "a reset inside a unification");
        for (node, parent) in self.parent.iter_mut().enumerate() {
            *parent = node as u32;
        }
        self.size.fill(1);
    }

    /// 公開の呼び出しの終わり。成功なら結びを残し、失敗なら結んだ順の逆に戻す。
    fn settle(&mut self, succeeded: bool) {
        if succeeded {
            self.trail.clear();
            return;
        }
        while self.undo().is_some() {}
    }
}

impl Table<'_> {
    pub fn unify(&mut self, a: Ty, b: Ty) -> Result<(), UnifyError> {
        debug_assert!(
            self.classes.trail.is_empty(),
            "a unification inside another"
        );
        let result = self.run_unify(vec![Task::Types(a, b)]);
        self.settle(result)
    }

    /// Leijenのscoped labelsの書き換えで単一化する(docs/spec/types.md)。
    pub fn unify_row(&mut self, a: &Row, b: &Row) -> Result<(), UnifyError> {
        debug_assert!(
            self.classes.trail.is_empty(),
            "a unification inside another"
        );
        let result = self.unify_row_unsettled(a, b);
        self.settle(result)
    }

    /// 類の結びを確かめずにrowを単一化する。公開の呼び出しの中で、後の束縛と一緒に`settle`する所が使う。
    pub(super) fn unify_row_unsettled(&mut self, a: &Row, b: &Row) -> Result<(), UnifyError> {
        self.run_unify(vec![Task::Rows(a.clone(), b.clone())])
    }

    /// 末尾を合わせ終えた2つのrowの、対にしたラベルの型引数を単一化する。左が単一化の左辺である。`settle`は呼び手が
    /// する。
    pub(super) fn unify_label_args(
        &mut self,
        pairs: Vec<(Label, Label)>,
    ) -> Result<(), UnifyError> {
        let mut tasks = Vec::new();
        push_label_args(&mut tasks, pairs);
        self.run_unify(tasks)
    }

    /// 公開の呼び出しの終わりで、この呼び出しの結びを残すか戻すかを決める。公開の呼び出しは入れ子にならない。
    /// `settled`に入れた組は、呼び出しが失敗しても残す。下の歩きがすべて成功して閉じた組だけを入れるためである。
    pub(super) fn settle<T>(&mut self, result: Result<T, UnifyError>) -> Result<T, UnifyError> {
        self.classes.settle(result.is_ok());
        result
    }

    fn run_unify(&mut self, tasks: Vec<Task>) -> Result<(), UnifyError> {
        let mut run = Run {
            tasks,
            labels: Vec::new(),
            open: Vec::new(),
            scrubbed: FxHashSet::default(),
            skips: 0,
        };
        while let Some(task) = run.tasks.pop() {
            let step = match task {
                Task::Types(a, b) => self.unify_types(a, b, &mut run),
                Task::Lin(a, b) => self.unify_arrow_lin(a, b),
                Task::Rows(a, b) => self.unify_rows(&a, &b, &mut run.tasks),
                Task::EnterLabel(left, right) => {
                    run.labels.push((left, right));
                    Ok(Meet::Equal)
                }
                Task::LeaveLabel => {
                    run.labels.pop();
                    Ok(Meet::Equal)
                }
                Task::Close => Ok(self.close(&mut run)),
            };
            match step {
                Ok(meet) => {
                    if let Some(top) = run.open.last_mut() {
                        top.meet = top.meet.max(meet);
                    }
                }
                Err(error) => {
                    return Err(match (error, run.labels.into_iter().next()) {
                        // 無限の型は型引数の不一致ではないので、E2005として報告させる(docs/spec/diagnostics.md)
                        (UnifyError::Occurs, _) => UnifyError::Occurs,
                        (error, None) => error,
                        (_, Some((left, right))) => UnifyError::EffectArgs { left, right },
                    });
                }
            }
        }
        Ok(())
    }

    /// 一番内側の開いている組を閉じ、その合わせ方を返す。下に`Error`が吸った仕事か定数を消した束縛があれば、自分の
    /// 結びと下でした結びを解く。解いた組は覚え、また歩かない。
    fn close(&mut self, run: &mut Run) -> Meet {
        let closed = run.open.pop().expect("a Close task closes an open pair");
        if closed.meet == Meet::Equal {
            return Meet::Equal;
        }
        while self.classes.trail.len() > closed.mark + 1 {
            let pair = self.classes.undo().expect("a union beneath the pair");
            self.settled.insert(pair);
        }
        let own = self.classes.undo().expect("the pair's own union");
        debug_assert_eq!(own, (closed.a, closed.b));
        if closed.meet == Meet::Scrubbed {
            run.scrubbed.insert(own);
        } else {
            self.settled.insert(own);
        }
        closed.meet
    }

    /// 2つの型の頭を比べる。複合の型の組は、飛ばせなければ結んでから子の組を積む。形は参照のまま照合し、子の
    /// `Ty`と`Row`だけを写し出す。
    fn unify_types(&mut self, a: Ty, b: Ty, run: &mut Run) -> Result<Meet, UnifyError> {
        let (a, b) = (self.resolve(a), self.resolve(b));
        if a == b {
            return Ok(Meet::Equal);
        }
        // 覚えた衝突の組は、類よりも先に引き、歩かずに歩き直したときと同じ誤りで失敗する
        if let Some(below) = self.clashed(a, b) {
            return Err(self.clash(run, below));
        }
        match (&self.shapes[a.0 as usize], &self.shapes[b.0 as usize]) {
            // 変数を先に束縛する。`Error`と単一化した変数も`Error`に束縛し、後の制約で診断を出させない
            (&TyShape::Var(var), _) => self.bind_var(var, b),
            (_, &TyShape::Var(var)) => self.bind_var(var, a),
            // `Error`が関わる制約からは診断を出さない(docs/spec/types.mdの「エラーの扱い」)
            (TyShape::Error, _) | (_, TyShape::Error) => Ok(Meet::Absorbed),
            (TyShape::Rigid(x), TyShape::Rigid(y)) if x == y => Ok(Meet::Equal),
            (TyShape::Con(x, xs, x_rows), TyShape::Con(y, ys, y_rows))
                if x == y && xs.len() == ys.len() && x_rows.len() == y_rows.len() =>
            {
                if let Some(meet) = self.classes.open(a, b, &self.settled, self.binds, run) {
                    return Ok(meet);
                }
                run.tasks.extend(
                    x_rows
                        .iter()
                        .zip(y_rows)
                        .rev()
                        .map(|(x, y)| Task::Rows(x.clone(), y.clone())),
                );
                run.tasks
                    .extend(xs.iter().zip(ys).rev().map(|(&x, &y)| Task::Types(x, y)));
                Ok(Meet::Equal)
            }
            (TyShape::Tuple(xs), TyShape::Tuple(ys)) if xs.len() == ys.len() => {
                if let Some(meet) = self.classes.open(a, b, &self.settled, self.binds, run) {
                    return Ok(meet);
                }
                run.tasks
                    .extend(xs.iter().zip(ys).rev().map(|(&x, &y)| Task::Types(x, y)));
                Ok(Meet::Equal)
            }
            (
                TyShape::Fn {
                    param: p1,
                    lin: l1,
                    row: r1,
                    ret: t1,
                },
                TyShape::Fn {
                    param: p2,
                    lin: l2,
                    row: r2,
                    ret: t2,
                },
            ) => {
                if let Some(meet) = self.classes.open(a, b, &self.settled, self.binds, run) {
                    return Ok(meet);
                }
                run.tasks.push(Task::Types(*t1, *t2));
                run.tasks.push(Task::Rows(r1.clone(), r2.clone()));
                run.tasks.push(Task::Lin(*l1, *l2));
                run.tasks.push(Task::Types(*p1, *p2));
                Ok(Meet::Equal)
            }
            _ => Err(self.clash(run, None)),
        }
    }

    /// 覚えた衝突の組なら、その下で最初に入ったラベルの組を返す。鍵は開いた複合の節点の組だけなので、ほかの組は
    /// 当たらない。逆の向きの組は引かない。ラベルは左のrowの順で対にするので、2つのラベルが衝突する組では、向きに
    /// よって最初に衝突するラベルが違う。
    fn clashed(&self, a: Ty, b: Ty) -> Option<Option<(Label, Label)>> {
        if self.clashes.is_empty() {
            return None;
        }
        self.clashes.get(&(a, b)).cloned()
    }

    /// 頭の衝突で失敗する。開いている組を、その下で最初に入ったラベルの組とともに覚える。ただし、開いてから
    /// `Run::stamp`が変わった組は覚えない(モジュールの5.)。`below`は、衝突した所の下で最初に入ったラベルの組で、覚えた組に当たったときだけ持つ。ラベルの中なら、
    /// 誤りは`run_unify`が一番外のラベルの組にする。
    fn clash(&mut self, run: &Run, below: Option<(Label, Label)>) -> UnifyError {
        let stamp = run.stamp(self.binds);
        for open in run.open.iter().filter(|open| open.stamp == stamp) {
            let first = run
                .labels
                .get(open.labels_len)
                .cloned()
                .or_else(|| below.clone());
            self.clashes.entry((open.a, open.b)).or_insert(first);
        }
        match below {
            Some((left, right)) => UnifyError::EffectArgs { left, right },
            None => UnifyError::Mismatch,
        }
    }

    /// 2つのrowを解決してラベルを組にし、末尾をその場で合わせてから、組ごとの型引数の仕事を積む。同じエフェクトの
    /// ラベルが複数あれば、それぞれのrowの中の順で対にする(scoped labels)。末尾が先なのは、型引数がそのrowの末尾の
    /// 変数を含むことがあり、先に単一化すると、解決した末尾が古くなって等式を1つ失うからである
    /// (docs/spec/types.mdの「関数型」)。
    fn unify_rows(&mut self, a: &Row, b: &Row, tasks: &mut Vec<Task>) -> Result<Meet, UnifyError> {
        let a = self.resolve_row(a);
        let b = self.resolve_row(b);
        let mut only_b = b.labels;
        let mut only_a = Vec::new();
        let mut pairs = Vec::new();
        for label in a.labels {
            match only_b.iter().position(|other| other.effect == label.effect) {
                Some(index) => pairs.push((label, only_b.remove(index))),
                None => only_a.push(label),
            }
        }
        let meet = self.unify_tails(a.tail, b.tail, only_a, only_b)?;
        push_label_args(tasks, pairs);
        Ok(meet)
    }

    /// 型変数を束縛する。束縛は表を変える2つの所の1つで、範囲を持つ定数の規則はここと`bind_row`だけが守らせる。
    /// 範囲の外へ出る定数を見つけたら、`escape_checked`が脱出を記録し、その定数を誤りの跡に置き換えた型を返すので、
    /// それに束縛する。定数は範囲の外に見えず、後の制約で診断を連ねない (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    fn bind_var(&mut self, var: TyVar, ty: Ty) -> Result<Meet, UnifyError> {
        let checked = self.escape_checked(Binding::Ty(var, ty))?;
        let ty = checked.binding.ty();
        let mu = self.ty_vars[var.0 as usize].linearity;
        debug_assert!(
            !self.solved,
            "a type variable bound after the Kinds were asked"
        );
        self.kind_at_most_when_solved(ty, Bound::Var(mu));
        let binding = &mut self.ty_vars[var.0 as usize].binding;
        // 上書きすると等式を1つ失い、型の合わないプログラムを受理して、安全なコードがメモリを壊しうる
        assert!(binding.is_none(), "a type variable bound twice");
        *binding = Some(ty);
        self.binds += 1;
        self.suspect(Member::Ty(var), checked.unchecked);
        Ok(checked.meet)
    }

    fn unify_arrow_lin(&mut self, a: ArrowLin, b: ArrowLin) -> Result<Meet, UnifyError> {
        match (a, b) {
            (ArrowLin::Known(x), ArrowLin::Known(y)) if x == y => Ok(Meet::Equal),
            (ArrowLin::Known(_), ArrowLin::Known(_)) => Err(UnifyError::Mismatch),
            (ArrowLin::Var(v), other) | (other, ArrowLin::Var(v)) => {
                let other = match other {
                    ArrowLin::Known(l) => Bound::Const(l),
                    ArrowLin::Var(w) => Bound::Var(w),
                };
                self.require_lin(Bound::Var(v), other);
                self.require_lin(other, Bound::Var(v));
                Ok(Meet::Equal)
            }
        }
    }
}

/// ラベルの組ごとの型引数の仕事を、前の組から順に取り出されるように積む。
fn push_label_args(tasks: &mut Vec<Task>, pairs: Vec<(Label, Label)>) {
    for (left, right) in pairs.into_iter().rev() {
        tasks.push(Task::LeaveLabel);
        tasks.extend(
            left.args
                .iter()
                .zip(&right.args)
                .rev()
                .map(|(&x, &y)| Task::Types(x, y)),
        );
        tasks.push(Task::EnterLabel(left, right));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::test_context;

    // 正しい単一化は束縛のない変数だけを渡すので、公開の関数からは確かめられない
    #[test]
    #[should_panic(expected = "a type variable bound twice")]
    fn binding_a_type_variable_twice_panics() {
        let context = test_context();
        let mut table = Table::new(&context);
        let ty = table.fresh_var();
        let TyShape::Var(var) = table.shapes[ty.0 as usize] else {
            unreachable!("a fresh variable is a variable")
        };
        let (int, string) = (table.int, table.string);
        assert!(table.bind_var(var, int).is_ok());
        let _ = table.bind_var(var, string);
    }
}
