//! 呼び出しの row の包含を、本体の検査の後でまとめて解く (docs/spec/types.md の「推論」)。呼び出し先の row の末尾が
//! row 変数の呼び出しは、末尾を今の row と単一化せずに包含として積んでおき、ここで最小の解を求める。

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use eml_hir::ExprId;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::kind::KindReason;
use crate::table::{Row, RowVar, Tail, Ty};

use super::body::{AmbientId, BodyCheck};
use super::report::AmbientSource;

/// 「呼び出し先の row `callee` が今の row `ambient` に含まれる」という制約。`callee` は、積んだ時点で解いた呼び出し先の
/// row 全体である。明示したラベルも持たせるのは、`mask` の残す数がその数で決まるためである。
pub(super) struct Inclusion {
    pub(super) callee: Row,
    pub(super) ambient: AmbientId,
    pub(super) source: AmbientSource,
    /// 呼び出しの式と矢印の番号。`mask` の表と同じキーである。
    pub(super) key: (ExprId, usize),
    pub(super) name: String,
}

/// 包含を1回たどった結果。
struct Visit {
    /// 呼び出し先の末尾。変数なら、それが束縛されたときにもう一度たどる。
    waits: Tail,
    /// 束縛した今のrowの末尾。何も束縛しなければ`Closed`である。
    bound: Tail,
}

impl Visit {
    /// 何も束縛せず、もうたどらなくてよい。
    const DONE: Visit = Visit {
        waits: Tail::Closed,
        bound: Tail::Closed,
    };
}

impl BodyCheck<'_, '_> {
    /// 積んだ包含を、ラベルの固定点、rigid な末尾の固定点、閉じる、確かめるの順に解く。`query` は REPL の `:type` で
    /// 問い合わせた式の型で、そこから閉じずに残す row 変数を決める。
    pub(super) fn solve_inclusions(&mut self, query: &[Ty]) {
        let inclusions = std::mem::take(&mut self.inclusions);
        self.add_missing_labels(&inclusions);
        self.extend_to_rigid_tails(&inclusions);
        let keep = self.kept_open(&inclusions, query);
        self.close_unused_tails(&inclusions, &keep);
        self.check_inclusions(inclusions);
        self.report_missing_effects();
    }

    /// 閉じずに残す row 変数。問い合わせた式の型に現れる変数と、それを末尾に持つ呼び出し先の包含の今の row の末尾を、
    /// 外側へたどって集める。途中のラムダやローカル関数の row を閉じると、4 の単一化で問い合わせの型の変数まで `<>` に
    /// 決まり、`:type fn f xs -> List.map (fn x -> f x) xs` の row が消えるためである。ただし、今の row と共有する末尾で、
    /// 今の row が呼び出し先より多くラベルを持つものは残さない。開いたままでは 4 の単一化が必ず誤りにし、閉じる解しか
    /// ないためである (自分の handler の中で自分を呼ぶローカル関数を問い合わせる形。docs/spec/types.md の「REPL の入力」)。
    fn kept_open(&mut self, inclusions: &[Inclusion], query: &[Ty]) -> FxHashSet<RowVar> {
        let (_, roots) = self.table.unsolved(query.iter().copied());
        if roots.is_empty() {
            return FxHashSet::default();
        }
        let mut closing: FxHashSet<RowVar> = FxHashSet::default();
        let mut outward: FxHashMap<RowVar, Vec<RowVar>> = FxHashMap::default();
        for inclusion in inclusions {
            let (Tail::Var(callee), Tail::Var(ambient)) = (
                self.table.resolved_tail(&inclusion.callee),
                self.ambient_tail(inclusion),
            ) else {
                continue;
            };
            if callee == ambient {
                let inner = self.table.resolve_row(&inclusion.callee);
                let extra = self
                    .table
                    .missing_from(&self.resolved_ambient(inclusion.ambient), &inner);
                if !extra.effects().is_empty() {
                    closing.insert(callee);
                }
            } else if !self.table.is_rigid_row(ambient) {
                outward.entry(callee).or_default().push(ambient);
            }
        }
        let mut keep: FxHashSet<RowVar> = FxHashSet::default();
        let mut work: Vec<RowVar> = roots;
        while let Some(var) = work.pop() {
            if closing.contains(&var) || !keep.insert(var) {
                continue;
            }
            work.extend(outward.get(&var).into_iter().flatten().copied());
        }
        keep
    }

    /// 何も足さなくなるまで、呼び出し先の row の今のラベルのうち足りないものを、今の row の自由な末尾に足す。
    fn add_missing_labels(&mut self, inclusions: &[Inclusion]) {
        // 足すラベルは、どれも始めたときにいずれかの呼び出し先か今のrowにあったラベルの写しである。有限の最小の解では、
        // あるrowの1つのエフェクトのラベルは、始めたときのrowから写ってきたものを重ねても、異なるrowのそのエフェクトの
        // ラベルの数の和を超えない。上限は、rowごとに、1つのエフェクトのラベルの数の最大を取って足した1つの数にする。
        // どのエフェクトの和もこれを超えず、rowごとに定数の手間で済む。呼び出しの輪をたどるたびに数が増える場合
        // (ローカル関数を値として渡したときや、高階の関数のrowで呼び出し先のrowの手前にラベルが付く場合) は有限の解が
        // なく、いずれ上限を超える。超えた呼び出し先からは足さないので、固定点は止まり、後の確かめがE2002を報告する。
        // 呼び出し先と今のrowが末尾を共有するときも足さない。足すたびに呼び出し先も伸びるためで、呼び出し先の自由な
        // 末尾を使わないことと同じである
        let mut rows: FxHashSet<Row> = FxHashSet::default();
        for inclusion in inclusions {
            rows.insert(self.resolved_ambient(inclusion.ambient));
            rows.insert(self.table.resolve_row(&inclusion.callee));
        }
        #[expect(clippy::disallowed_methods, reason = "和は順によらない")]
        let limit: usize = rows.iter().map(|row| row.effects().repeat()).sum();
        self.sweep(inclusions.len(), |this, index| {
            let inclusion = &inclusions[index];
            let callee = this.table.resolve_row(&inclusion.callee);
            if callee.effects().repeat() > limit {
                return Visit::DONE;
            }
            let waits = callee.tail;
            let ambient = this.resolved_ambient(inclusion.ambient);
            let missing = this.table.missing_from(&callee, &ambient);
            if missing.effects().is_empty() {
                return Visit {
                    waits,
                    ..Visit::DONE
                };
            }
            let ambient = ambient.tail;
            // 足せない呼び出し先は、伸びても足せないままである
            if waits == ambient {
                return Visit::DONE;
            }
            let end = Row::end(ambient);
            match this.at_call(inclusion, |this| this.table.add_labels(&end, missing)) {
                Ok(true) => Visit {
                    waits,
                    bound: ambient,
                },
                Ok(false) => Visit::DONE,
                Err(_) => {
                    this.report_infinite_row(inclusion);
                    Visit::DONE
                }
            }
        });
    }

    /// 包含を積んだ順に繰り返したどり、どの末尾も束縛されなくなるまで続ける。2周目からは、呼び出し先の末尾が前に
    /// たどった後で束縛された包含だけをたどる。ほかの包含をたどっても何も変わらないので、束縛とその順は、毎回すべてを
    /// たどるのと同じである。すべてをたどると、呼ばれる関数が後にある呼び出しの列で、1周に1つしか進まず、手間が
    /// 包含の数の2乗になる(docs/spec/types.mdの「呼び出しの包含を解く」)。
    fn sweep(&mut self, count: usize, mut visit: impl FnMut(&mut Self, usize) -> Visit) {
        // たどる周と包含の番号。番号の順に並んでいるので、初めからヒープの形である
        let mut due: BinaryHeap<Reverse<(usize, usize)>> =
            (0..count).map(|index| Reverse((0, index))).collect();
        let mut waiting: FxHashMap<RowVar, Vec<usize>> = FxHashMap::default();
        while let Some(Reverse((round, index))) = due.pop() {
            let Visit { waits, bound } = visit(self, index);
            if let Tail::Var(callee) = waits {
                waiting.entry(callee).or_default().push(index);
            }
            if let Tail::Var(ambient) = bound {
                for grown in waiting.remove(&ambient).into_iter().flatten() {
                    due.push(Reverse((round + usize::from(grown <= index), grown)));
                }
            }
        }
    }

    /// ラベルを足すと今のrowが自分を含む呼び出しをE2005にする。予算より深い束ね手を閉路のパスが報告するときと
    /// 同じく、ラベルを持ち込む呼び出しを指す。
    fn report_infinite_row(&mut self, inclusion: &Inclusion) {
        if self.failed_calls.insert(inclusion.key.0) {
            let range = self.body.exprs[inclusion.key.0].range;
            self.diagnostics
                .push(super::infinite_type(self.file, range));
        }
    }

    /// 呼び出し先の row の末尾が rigid な変数なら、今の row の自由な末尾をその変数に束縛する。ラベルを足し終えた後で
    /// 束縛するので、呼ぶ順序によらない。
    fn extend_to_rigid_tails(&mut self, inclusions: &[Inclusion]) {
        self.sweep(inclusions.len(), |this, index| {
            let inclusion = &inclusions[index];
            let waits = this.table.resolved_tail(&inclusion.callee);
            let Tail::Var(rigid) = waits else {
                return Visit::DONE;
            };
            if !this.table.is_rigid_row(rigid) {
                return Visit {
                    waits,
                    ..Visit::DONE
                };
            }
            let ambient = this.ambient_tail(inclusion);
            let end = Row::end(ambient);
            if this.at_call(inclusion, |this| this.table.extend_to_rigid(&end, rigid)) {
                Visit {
                    bound: ambient,
                    ..Visit::DONE
                }
            } else {
                Visit::DONE
            }
        });
    }

    /// どの引数からもエフェクトが入らなかった呼び出し先の末尾を`<>`に閉じる。ラベルとrigidな末尾は前の2つの手順で
    /// もうrowに入っているので、残った自由な末尾にはどこにも求めがなく、`<>`が最小の解である。今のrowと共有する
    /// 末尾も、今のrowのラベルの型引数に現れる末尾も閉じる。閉じないと、後の確かめの単一化がそれを自分を含むrowに
    /// して、有限の型を持つ本体がE2005になる。閉じた呼び出し先のラベルは今のrowの最も内側のラベルと対になり、節の
    /// 継続`k`を同じエフェクトのhandlerの中で呼ぶ形でも、rigidな末尾の`mask`と同じhandlerに届く
    /// (docs/spec/types.mdの「呼び出しの包含を解く」)。型は歩かないので、時間は包含の数に比例する。
    fn close_unused_tails(&mut self, inclusions: &[Inclusion], keep: &FxHashSet<RowVar>) {
        for inclusion in inclusions {
            self.at_call(inclusion, |this| {
                this.table.close_free_tail(&inclusion.callee, keep)
            });
        }
    }

    /// 包含を積んだ順に確かめ、誤りと `mask` を呼び出しの位置で記録する。
    fn check_inclusions(&mut self, inclusions: Vec<Inclusion>) {
        for inclusion in inclusions {
            let Inclusion {
                callee,
                ambient,
                source,
                key,
                name,
            } = inclusion;
            let range = self.body.exprs[key.0].range;
            let report = !self.failed_calls.contains(&key.0);
            let included = self.with_ambient(ambient, source, |this| {
                this.include_call_row(callee, key, range, &name, report)
            });
            if !included {
                self.failed_calls.insert(key.0);
            }
        }
    }

    fn ambient_tail(&self, inclusion: &Inclusion) -> Tail {
        self.table.resolved_tail(self.ambient(inclusion.ambient))
    }

    /// row を束縛すると多重度の制約が足されるので、その由来を包含の呼び出しの範囲にする。
    fn at_call<T>(&mut self, inclusion: &Inclusion, change: impl FnOnce(&mut Self) -> T) -> T {
        let range = self.body.exprs[inclusion.key.0].range;
        self.with_kind_origin(range, KindReason::Unified, change)
    }
}
