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
//!    結びを残さないので、同じ大きな組の失敗する単一化は、そのたびに歩き直す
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
//!
//! `unify`は対称な等式であり、`flow_into`は`expected`の写しを作ってそれと単一化するので、`expected`そのものとは
//! 結ばない(docs/implementation/architecture.mdの「`eml_types`の内部」)。

use rustc_hash::FxHashSet;

use super::level::Member;
use super::*;

/// 単一化の機械の仕事。`Lin`と`Tails`は、子を順に単一化する間にする仕事である。子の仕事は、する順の逆に積む。
enum Task {
    Types(Ty, Ty),
    Lin(ArrowLin, ArrowLin),
    Rows(Row, Row),
    /// 解決した2つのrowの末尾と、相手の側にないラベル。ラベルの組の型引数を単一化した後に末尾を合わせる。
    Tails {
        a: Tail,
        b: Tail,
        only_a: Vec<Label>,
        only_b: Vec<Label>,
    },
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

/// 広げて、まだ閉じていない組。`mark`は、組が自分を結ぶ前の`trail`の長さである。
struct Open {
    a: Ty,
    b: Ty,
    mark: usize,
    meet: Meet,
}

/// 1回の機械の実行の状態。`labels`は今入っているラベルの組で、一番外が先頭である。`scrubbed`は、下に定数を消した
/// 束縛があって閉じた組で、この実行の間だけ飛ばす。
struct Run {
    tasks: Vec<Task>,
    labels: Vec<(Label, Label)>,
    open: Vec<Open>,
    scrubbed: FxHashSet<(Ty, Ty)>,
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
    fn open(&mut self, a: Ty, b: Ty, settled: &FxHashSet<(Ty, Ty)>, run: &mut Run) -> Option<Meet> {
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
            return Some(Meet::Scrubbed);
        }
        run.open.push(Open {
            a,
            b,
            mark: self.trail.len(),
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
        let result = self.run_unify(Task::Types(a, b));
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
        self.run_unify(Task::Rows(a.clone(), b.clone()))
    }

    /// 公開の呼び出しの終わりで、この呼び出しの結びを残すか戻すかを決める。公開の呼び出しは入れ子にならない。
    /// `settled`に入れた組は、呼び出しが失敗しても残す。下の歩きがすべて成功して閉じた組だけを入れるためである。
    pub(super) fn settle<T>(&mut self, result: Result<T, UnifyError>) -> Result<T, UnifyError> {
        self.classes.settle(result.is_ok());
        result
    }

    fn run_unify(&mut self, first: Task) -> Result<(), UnifyError> {
        let mut run = Run {
            tasks: vec![first],
            labels: Vec::new(),
            open: Vec::new(),
            scrubbed: FxHashSet::default(),
        };
        while let Some(task) = run.tasks.pop() {
            let step = match task {
                Task::Types(a, b) => self.unify_types(a, b, &mut run),
                Task::Lin(a, b) => self.unify_arrow_lin(a, b),
                Task::Rows(a, b) => {
                    self.unify_rows(&a, &b, &mut run.tasks);
                    Ok(Meet::Equal)
                }
                Task::Tails {
                    a,
                    b,
                    only_a,
                    only_b,
                } => self.unify_tails(a, b, only_a, only_b),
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
                if let Some(meet) = self.classes.open(a, b, &self.settled, run) {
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
                if let Some(meet) = self.classes.open(a, b, &self.settled, run) {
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
                if let Some(meet) = self.classes.open(a, b, &self.settled, run) {
                    return Ok(meet);
                }
                run.tasks.push(Task::Types(*t1, *t2));
                run.tasks.push(Task::Rows(r1.clone(), r2.clone()));
                run.tasks.push(Task::Lin(*l1, *l2));
                run.tasks.push(Task::Types(*p1, *p2));
                Ok(Meet::Equal)
            }
            _ => Err(UnifyError::Mismatch),
        }
    }

    /// 2つのrowを解決してラベルを組にし、組ごとの型引数の単一化と、最後に末尾の仕事を積む。同じエフェクトの
    /// ラベルが複数あれば、それぞれのrowの中の順で対にする(scoped labels)。末尾は今解決したものを合わせる。
    fn unify_rows(&self, a: &Row, b: &Row, tasks: &mut Vec<Task>) {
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
        tasks.push(Task::Tails {
            a: a.tail,
            b: b.tail,
            only_a,
            only_b,
        });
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

    /// 型変数を束縛する。束縛は表を変える2つの所の1つで、範囲を持つ定数の規則はここと`bind_row`だけが守らせる。
    /// 範囲の外へ出る定数を見つけたら、`escape_checked`が脱出を記録し、その定数を誤りの跡に置き換えた型を返すので、
    /// それに束縛する。定数は範囲の外に見えず、後の制約で診断を連ねない (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    fn bind_var(&mut self, var: TyVar, ty: Ty) -> Result<Meet, UnifyError> {
        let checked = self.escape_checked(Binding::Ty(var, ty))?;
        let ty = checked.binding.ty();
        let mu = self.ty_vars[var.0 as usize].linearity;
        // 束ねる前に`var`を`Var(μ)`として覚えた上限は、この制約で束ねた型の上限にも届く(`kind_bound`)
        let bound = self.kind_bound(ty);
        self.require_lin(bound, Bound::Var(mu));
        self.ty_vars[var.0 as usize].binding = Some(ty);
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
