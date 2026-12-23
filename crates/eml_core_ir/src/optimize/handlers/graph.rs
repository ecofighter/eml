//! handlerへの特殊化が回をまたいで持つ、関数ごとの事実と直接の呼び出しの表(docs/spec/core-ir.mdの「入れ子の handler」)。
//! 回が書き換えた関数と作った関数だけを数え直し、`yields`の印も、Hに触れるかの判断のうちエフェクトに依らない部分も、
//! そこから呼ぶ側へたどって届く関数だけで求め直す。次の回で見直す`handle`も、その届く関数に依るものに限る。回ごとに
//! プログラム全体や残ったすべての`handle`を見直すと、入れ子の段の数とプログラムの大きさの積の手間になるためである。

use std::collections::BTreeSet;
use std::collections::hash_map::Entry;

use rustc_hash::FxHashMap;

use super::super::known::wrapper;
use super::super::yields::{handled, yields_locally};
use super::{handles, touch};
use crate::{CoreFn, FnRef, Program};
use eml_lir::FnIdx;

/// 1つの関数のコードだけで決まる事実。
#[derive(Default)]
struct Facts {
    /// 直接呼ぶ関数の番号。昇順で重なりがない。
    callees: Vec<u32>,
    /// 値として使う関数(`FnRef::Value`)。重なりを数える。
    values: Vec<FnIdx>,
    /// `values`の番号。昇順で重なりがない。
    values_set: Vec<u32>,
    /// `handle`が本体、節、`return`の節として使う関数(`yields::handled`)。重なりを数える。
    handled: Vec<FnIdx>,
    /// `handled`の番号。昇順で重なりがない。
    handled_set: Vec<u32>,
    wrapper: bool,
    yields_locally: bool,
    /// エフェクトに依らずにHに触れる文を持つ(`touch::local`)。
    generic: bool,
    /// `perform`するエフェクト。昇順で重なりがない。
    performs: Vec<u32>,
    /// `handle`の文を持つ。
    holder: bool,
}

impl Facts {
    fn of(function: &CoreFn) -> Facts {
        let mut callees = Vec::new();
        let mut values = Vec::new();
        function.for_each_fn_ref(|target, kind| match kind {
            FnRef::Direct => callees.push(target.0),
            FnRef::Value => values.push(target),
        });
        callees.sort_unstable();
        callees.dedup();
        let mut targets = Vec::new();
        handled(function, |target| targets.push(target));
        let mut values_set: Vec<u32> = values.iter().map(|target| target.0).collect();
        values_set.sort_unstable();
        values_set.dedup();
        let mut handled_set: Vec<u32> = targets.iter().map(|target| target.0).collect();
        handled_set.sort_unstable();
        handled_set.dedup();
        let (generic, performs) = touch::local(function);
        Facts {
            callees,
            values,
            values_set,
            handled: targets,
            handled_set,
            wrapper: wrapper(function).is_some(),
            yields_locally: yields_locally(function),
            generic,
            performs,
            holder: handles(function),
        }
    }
}

/// プログラムの関数の事実と、そこから引く表。
pub(super) struct Graph {
    facts: Vec<Facts>,
    /// 関数ごとの、それを直接呼ぶ関数。
    callers: Vec<Vec<FnIdx>>,
    /// 関数ごとの、それを本体、節、`return`の節として使う`handle`を持つ関数。
    owners: Vec<Vec<FnIdx>>,
    /// 関数ごとの、それを値として使う関数。
    referrers: Vec<Vec<FnIdx>>,
    /// 関数ごとの、`handle`が使う数と値として使われる数。印を付け直さない関数(`keeps`)を決める。
    handled: Vec<u32>,
    values: Vec<u32>,
    /// 関数ごとの、エフェクトに依らずにHに触れるか(`touch::Touch`)。
    reaches: Vec<bool>,
    /// 番号の集合。`handle`の文を持つ関数と、エフェクトごとの`perform`する関数。
    holders: BTreeSet<u32>,
    performers: FxHashMap<u32, BTreeSet<u32>>,
}

impl Graph {
    /// 表と、最初の回で見直す`handle`を持つ関数(`handle`の文を持つすべての関数)。
    pub(super) fn new(program: &Program) -> (Graph, Vec<FnIdx>) {
        let mut graph = Graph {
            facts: Vec::new(),
            callers: Vec::new(),
            owners: Vec::new(),
            referrers: Vec::new(),
            handled: Vec::new(),
            values: Vec::new(),
            reaches: Vec::new(),
            holders: BTreeSet::new(),
            performers: FxHashMap::default(),
        };
        let all: Vec<FnIdx> = (0..program.functions.len())
            .map(|index| FnIdx(index as u32))
            .collect();
        graph.update(program, &all);
        let (members, at) = graph.region(&all);
        graph.settle_reaches(&members, &at);
        let holders = graph.holders.iter().map(|&index| FnIdx(index)).collect();
        (graph, holders)
    }

    /// `handle`の文を持つ関数。番号の順に並ぶ。
    pub(super) fn holders(&self) -> impl Iterator<Item = FnIdx> + '_ {
        self.holders.iter().map(|&index| FnIdx(index))
    }

    /// エフェクトに依らずにHに触れるか。
    pub(super) fn reaches(&self, function: FnIdx) -> bool {
        self.reaches[function.0 as usize]
    }

    /// `effect`を`perform`する関数。
    pub(super) fn performers(&self, effect: u32) -> impl Iterator<Item = FnIdx> + '_ {
        self.performers
            .get(&effect)
            .into_iter()
            .flatten()
            .map(|&index| FnIdx(index))
    }

    pub(super) fn callers(&self, function: FnIdx) -> &[FnIdx] {
        &self.callers[function.0 as usize]
    }

    /// 回が`changed`の関数(書き換えたか足した関数)を変えた後に、表と`yields`の印を直す。返すのは、次の回で見直す
    /// `handle`を持つ関数で、番号の順に並ぶ。
    ///
    /// `handle`を特殊化してよいかの判断(`super::eligible`)が読むのは、次のものだけである。
    ///
    /// - `handle`を持つ関数のコード
    /// - 本体、節、`return`の節のコード
    /// - 節が`closure`で値として使う関数のコード(`super::keeps_k`が、包む関数かを見る)
    /// - 本体から直接の呼び出しでたどれる関数のコード、印、Hに触れるか、translateの印
    ///
    /// 印とHに触れるかは、直接の呼び出しでたどれる関数のコードと、印を付け直すかどうかで決まる。そのため、変わった
    /// 関数と、そこから呼ぶ側へたどって届く関数(`region`)のどれも読まない判断は変わらない。次の回で見直すのは、
    /// 変わった関数が持つ`handle`と、本体、節、`return`の節が`region`にある`handle`と、変わった関数を値として使う
    /// 節を持つ`handle`である。前の回で特殊化しなかったほかの`handle`は、次の回でも特殊化しない。
    ///
    /// 手間は、変わった関数の事実と、`region`の関数と呼び出しと、見直す`handle`の数に比例する。変わった関数は、その回が
    /// 書き換えた`handle`を持つ関数と作った関数で、どの`handle`も1度だけ特殊化されるので、すべての回の和は作った
    /// コードと`handle`の数で抑えられる。`region`は変わった関数を直接呼ぶ関数をたどる。作った関数を直接呼ぶのは、
    /// 同じ回に作った関数と書き換えた関数だけである。2回目からの回で書き換わるのは、内側の`handle`の特殊化で経路が
    /// 通るようになった`handle`を持つ関数で、内側の`handle`の本体と節(値としてだけ使われ、直接は呼ばれない)か、前の回に
    /// 作った複製である。そのため、入れ子の`handle`の`region`は回ごとに定数の大きさで、全体は入れ子の段の数に比例する。
    /// 直接の呼び出しの長い鎖が、入れ子の段ごとに書き換わる関数を呼ぶ形だけが、段の数と鎖の長さの積になる。
    pub(super) fn settle(&mut self, program: &mut Program, changed: &[FnIdx]) -> Vec<FnIdx> {
        let dirty = self.update(program, changed);
        let (members, at) = self.region(&dirty);
        self.settle_yields(program, &members, &at);
        self.settle_reaches(&members, &at);
        let mut next: BTreeSet<u32> = changed
            .iter()
            .map(|function| function.0)
            .filter(|index| self.holders.contains(index))
            .collect();
        for &function in &members {
            next.extend(self.owners[function.0 as usize].iter().map(|owner| owner.0));
        }
        for &function in changed {
            for &referrer in &self.referrers[function.0 as usize] {
                next.extend(self.owners[referrer.0 as usize].iter().map(|owner| owner.0));
            }
        }
        next.into_iter().map(FnIdx).collect()
    }

    /// 印を付け直さない関数か(`yields::kept_marks`と同じ規則)。
    fn keeps(&self, function: FnIdx) -> bool {
        let index = function.0 as usize;
        index < self.facts.len()
            && (self.handled[index] > 0 || (self.facts[index].wrapper && self.values[index] > 0))
    }

    /// `changed`の関数の事実を数え直す。返すのは、印を付け直す起点になる関数で、`changed`と、印を付け直すかどうかが
    /// 変わった関数である。
    fn update(&mut self, program: &Program, changed: &[FnIdx]) -> Vec<FnIdx> {
        let count = program.functions.len();
        let fresh: Vec<Facts> = changed
            .iter()
            .map(|&function| Facts::of(program.function(function)))
            .collect();
        // 数が変わりうる関数の、変える前の印を付け直さないか
        let mut targets: Vec<FnIdx> = Vec::new();
        for (&function, facts) in changed.iter().zip(&fresh) {
            let old = self.facts.get(function.0 as usize);
            targets.extend(
                old.into_iter()
                    .flat_map(|old| old.handled.iter().chain(&old.values))
                    .chain(facts.handled.iter().chain(&facts.values)),
            );
        }
        targets.sort_unstable_by_key(|target| target.0);
        targets.dedup();
        let before: Vec<bool> = targets.iter().map(|&target| self.keeps(target)).collect();
        self.facts.resize_with(count, Facts::default);
        self.callers.resize_with(count, Vec::new);
        self.owners.resize_with(count, Vec::new);
        self.referrers.resize_with(count, Vec::new);
        self.handled.resize(count, 0);
        self.values.resize(count, 0);
        self.reaches.resize(count, false);
        for (&function, facts) in changed.iter().zip(fresh) {
            let old = std::mem::replace(&mut self.facts[function.0 as usize], facts);
            self.replace(function, &old);
        }
        let mut dirty: Vec<FnIdx> = changed.to_vec();
        dirty.extend(
            targets
                .into_iter()
                .zip(before)
                .filter(|&(target, kept)| self.keeps(target) != kept)
                .map(|(target, _)| target),
        );
        dirty
    }

    /// `function`の事実が`old`から今のものに変わったので、引く表を直す。
    fn replace(&mut self, function: FnIdx, old: &Facts) {
        let new = &self.facts[function.0 as usize];
        for (table, old, new) in [
            (&mut self.callers, &old.callees, &new.callees),
            (&mut self.owners, &old.handled_set, &new.handled_set),
            (&mut self.referrers, &old.values_set, &new.values_set),
        ] {
            for &target in difference(old, new) {
                table[target as usize].retain(|&from| from != function);
            }
            for &target in difference(new, old) {
                table[target as usize].push(function);
            }
        }
        for (counts, old, new) in [
            (&mut self.handled, &old.handled, &new.handled),
            (&mut self.values, &old.values, &new.values),
        ] {
            for &target in old {
                counts[target.0 as usize] -= 1;
            }
            for &target in new {
                counts[target.0 as usize] += 1;
            }
        }
        if new.holder {
            self.holders.insert(function.0);
        } else {
            self.holders.remove(&function.0);
        }
        for &effect in difference(&old.performs, &new.performs) {
            if let Some(set) = self.performers.get_mut(&effect) {
                set.remove(&function.0);
            }
        }
        for &effect in difference(&new.performs, &old.performs) {
            self.performers
                .entry(effect)
                .or_default()
                .insert(function.0);
        }
    }

    /// `seeds`から直接の呼び出しを呼ぶ側へたどって届く関数と、その並びの中の位置。たどった順に並ぶ。
    fn region(&self, seeds: &[FnIdx]) -> (Vec<FnIdx>, FxHashMap<FnIdx, usize>) {
        let mut at: FxHashMap<FnIdx, usize> = FxHashMap::default();
        let mut members: Vec<FnIdx> = Vec::new();
        let mut visit = |function: FnIdx, members: &mut Vec<FnIdx>| {
            if let Entry::Vacant(entry) = at.entry(function) {
                entry.insert(members.len());
                members.push(function);
            }
        };
        for &function in seeds {
            visit(function, &mut members);
        }
        let mut next = 0;
        while let Some(&callee) = members.get(next) {
            next += 1;
            for &caller in self.callers(callee) {
                visit(caller, &mut members);
            }
        }
        (members, at)
    }

    /// `members`(`region`の関数)の`yields`の印を、最小の固定点で付け直す(`yields::recompute_yields`と同じ規則)。
    /// 届かない関数は、自分も、直接の呼び出しでたどれる関数も、コードと印を付け直すかどうかが変わっていない。前の
    /// 付け直しの印はその固定点なので、全体を付け直しても変わらない。付け直すのは、今の印が立ち、付け直さない関数で
    /// ないものである。
    fn settle_yields(
        &self,
        program: &mut Program,
        members: &[FnIdx],
        at: &FxHashMap<FnIdx, usize>,
    ) {
        let marks = {
            let program = &*program;
            self.fixpoint(
                members,
                at,
                |function| program.function(function).yields,
                |function| !self.keeps(function) && program.function(function).yields,
                |function| self.facts[function.0 as usize].yields_locally,
            )
        };
        for (&function, yields) in members.iter().zip(marks) {
            program.functions[function.0 as usize].yields = yields;
        }
    }

    /// `members`の、エフェクトに依らずにHに触れるかを求め直す。届かない関数の値が変わらないのは`settle_yields`と
    /// 同じ理由による。
    fn settle_reaches(&mut self, members: &[FnIdx], at: &FxHashMap<FnIdx, usize>) {
        let reaches = self.fixpoint(
            members,
            at,
            |function| self.reaches[function.0 as usize],
            |_| true,
            |function| self.facts[function.0 as usize].generic,
        );
        for (&function, value) in members.iter().zip(reaches) {
            self.reaches[function.0 as usize] = value;
        }
    }

    /// 呼ぶ側について閉じた`members`の中で、最小の固定点を求める。`open`な関数は、`local`か、直接呼ぶ関数のどれかが
    /// 立てば立つ。ほかの関数は今の値(`current`)のままである。`members`の外の関数の値は今の値である。
    fn fixpoint(
        &self,
        members: &[FnIdx],
        at: &FxHashMap<FnIdx, usize>,
        current: impl Fn(FnIdx) -> bool,
        open: impl Fn(FnIdx) -> bool,
        local: impl Fn(FnIdx) -> bool,
    ) -> Vec<bool> {
        let mut values = vec![false; members.len()];
        let mut raised = Vec::new();
        for (index, &function) in members.iter().enumerate() {
            let starts = if open(function) {
                local(function)
                    || self.facts[function.0 as usize]
                        .callees
                        .iter()
                        .any(|&callee| {
                            let callee = FnIdx(callee);
                            !at.contains_key(&callee) && current(callee)
                        })
            } else {
                current(function)
            };
            values[index] = starts;
            if starts {
                raised.push(function);
            }
        }
        while let Some(callee) = raised.pop() {
            for &caller in self.callers(callee) {
                if open(caller) && !std::mem::replace(&mut values[at[&caller]], true) {
                    raised.push(caller);
                }
            }
        }
        values
    }
}

/// 昇順で重なりのない`a`の、`b`にない要素。
fn difference<'a, T: Ord>(a: &'a [T], b: &'a [T]) -> impl Iterator<Item = &'a T> + 'a {
    a.iter().filter(move |item| b.binary_search(item).is_err())
}
