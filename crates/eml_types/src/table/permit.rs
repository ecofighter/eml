//! 許し (`IO`、`Panic`、`Heap h`) の関係 (docs/spec/types.mdの「許しのラベルを決める」)。許しには対になる相手がないの
//! で、2つのrowを比べても何も決めない。rowの許しは、書いたものと、書いた末尾の変数`x`の集合`π(x)`
//! (`RowVarInfo::permits`) の和である。束縛はたどらない。
//!
//! 1つの関係は、`from`の許しがどれも`to`に許されることを求める。等しさは両向きの関係である。許しは、関係を足すたびに、
//! 求める所から許さなければならない所へ流れる。最小の解だけを作るので、流す順は結果を変えず、受け取れないrowに着いた許
//! しは後で受け取れるようにはならない。変数と許しの組は1度しか入らないので、流れは終わる。
//!
//! `Heap h`だけは、本体を読み終えて領域が決まってから流す (`solve_regions`)。

use super::flow::Edge;
use super::level::Binding;
use super::*;
use crate::walk::any_preorder;

#[derive(Default)]
pub(super) struct Permits {
    /// 領域のラベルを書いた側から出る関係。
    regions: Vec<u32>,
    /// 終わった公開の呼び出しまでの関係の数。失敗した呼び出しの関係は捨てる。
    kept: usize,
    /// 今の公開の呼び出しが変えた集合の、変える前の値。
    trail: Vec<(RowVar, Labels)>,
    /// 今の公開の呼び出しが流した許しを受け取れなかった、前の呼び出しの番号と、その許し。
    late: Vec<(u32, EffectSet)>,
}

/// 本体を読み終えてから、rowが受け取れないと分かった領域のラベル。
pub(crate) struct Refusal {
    pub from: Row,
    pub to: Row,
    pub origin: Provenance,
    pub call: Option<u32>,
    /// 1つの所に足りないラベル。
    pub missing: Vec<Label>,
}

impl Table<'_> {
    /// 前の公開の呼び出しが、変えた集合を残すか戻すかを決め終えているか。公開の呼び出しの始まりで確かめる。失敗を戻す所が、
    /// 残した集合まで戻さないためである。
    pub(super) fn permits_settled(&self) -> bool {
        self.permits.trail.is_empty()
    }

    /// 推論用のrow変数で終わるなら、その変数。
    fn open_var(&self, row: &Row) -> Option<RowVar> {
        match row.tail {
            Tail::Var(var) if !self.is_rigid_row(var) => Some(var),
            _ => None,
        }
    }

    /// `from`の許しがもうすべて`to`にあり、後も増えないか。
    fn settled_within(&self, from: &Row, to: &Row) -> bool {
        self.open_var(from).is_none()
            && (from.effects().permits() == 0
                || self.only(&self.permitted(from), to).effects().is_empty())
    }

    /// 書いた2つのrow`a`と`b`の許しの関係を足す。`both`なら両向きである。許しを受け取れないrowに着けば誤りを返す。
    pub(super) fn relate(
        &mut self,
        a: &Row,
        b: &Row,
        both: bool,
        edge: Option<u32>,
    ) -> Result<(), UnifyError> {
        if self.settled_within(a, b) && (!both || self.settled_within(b, a)) {
            return Ok(());
        }
        let first = edge.unwrap_or_else(|| self.edge(a, b, None, false));
        let edges = [
            first,
            if both {
                self.edge(b, a, None, false)
            } else {
                first
            },
        ];
        let edges = &edges[..if both { 2 } else { 1 }];
        for (&edge, from) in edges.iter().zip([a, b]) {
            if let Some(var) = self.open_var(from) {
                self.row_vars[var.0 as usize].flows.push(edge);
            }
        }
        let mut refused = Vec::new();
        for (&edge, (from, to)) in edges.iter().zip([(a, b), (b, a)]) {
            let mut new = self.permitted(from);
            if !new.args().is_empty() {
                self.permits.regions.push(edge);
                refused.extend(self.absent_region(edge, from, to));
                new = self.retain_sets(&new, |_, _| false);
            }
            if let Some(var) = self.open_var(from) {
                let held = self.retain_sets(&self.row_vars[var.0 as usize].permits, |_, _| false);
                new = self.concat(&held, &new);
            }
            self.flow(edge, new, &mut refused);
        }
        let mut missing = EffectSet::default();
        for (edge, more) in refused {
            match self.inclusions.all[edge as usize].call {
                // 前の呼び出しのrowに後から足りなくなった。誤りはその呼び出しのものである
                Some(earlier) if edge != first => {
                    self.permits.late.push((earlier, more.effects().clone()));
                }
                _ => missing = self.context.plus(&missing, more.effects()),
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        Err(UnifyError::MissingEffects(missing))
    }

    /// 決まった領域のラベルだけを書き、伸びないrow`to`に、`from`が書いた領域のラベルが足りないか。
    fn absent_region(&self, edge: u32, from: &Row, to: &Row) -> Option<(u32, Labels)> {
        let fixed = self.open_var(to).is_none() && to.tail != Tail::Error;
        if !fixed || self.has_open(&self.set_labels(to)) {
            return None;
        }
        let only = self.only(&self.permitted(from), to);
        let only = self.retain_sets(&only, |_, region| self.is_decided(region));
        let only = self.region_labels(&only);
        (!only.effects().is_empty()).then_some((edge, only))
    }

    /// 領域のラベルだけを残す。
    fn region_labels(&self, labels: &Labels) -> Labels {
        self.row(self.set_labels(labels), Tail::Closed)
            .with_tail(())
    }

    /// ラベルを合わせた結果と、許しの関係を足した結果の両方。足りないエフェクトは1つの誤りにまとめる。
    pub(super) fn both(
        &self,
        labels: Result<(), UnifyError>,
        permits: Result<(), UnifyError>,
    ) -> Result<(), UnifyError> {
        match (labels, permits) {
            (Err(UnifyError::MissingEffects(a)), Err(UnifyError::MissingEffects(b))) => {
                Err(UnifyError::MissingEffects(self.context.plus(&a, &b)))
            }
            (Err(UnifyError::Mismatch), _) => Err(UnifyError::Mismatch),
            // 足りないエフェクトを、ほかの誤りより先に言う
            (labels, permits) => permits.and(labels),
        }
    }

    /// `new`を`edge`に沿って流す。受け取れないrowに着いたものは`refused`に入れる。
    fn flow(&mut self, edge: u32, new: Labels, refused: &mut Vec<(u32, Labels)>) {
        if new.effects().is_empty() {
            return;
        }
        let mut work = vec![(edge, new)];
        while let Some((edge, new)) = work.pop() {
            let Edge { to, dropped, .. } = &self.inclusions.all[edge as usize];
            if *dropped {
                continue;
            }
            let to = to.clone();
            let new = self.only(&new, &to);
            if new.effects().is_empty() {
                continue;
            }
            let Some(var) = self.open_var(&to) else {
                if to.tail != Tail::Error {
                    refused.push((edge, new));
                }
                continue;
            };
            let held = self.row_vars[var.0 as usize].permits.clone();
            let new = self.only(&new, &held);
            let new = self.within_scope(var, edge, new);
            if new.effects().is_empty() {
                continue;
            }
            self.row_vars[var.0 as usize].permits = self.concat(&new, &held);
            self.permits.trail.push((var, held));
            let flows = &self.row_vars[var.0 as usize].flows;
            work.extend(flows.iter().map(|&next| (next, new.clone())));
        }
    }

    /// 変数より深い範囲の領域のラベルを除き、脱出として記録する。領域のラベルが流れるのは束縛が終わった後なので、変数の
    /// 深さはもう変わらない。
    fn within_scope(&mut self, var: RowVar, edge: u32, new: Labels) -> Labels {
        if new.args().is_empty() {
            return new;
        }
        let info = &self.row_vars[var.0 as usize];
        let level = info.level.get().min(info.seen.get());
        let deeper = |region: Ty| {
            let mut found = None;
            let _walk = self.start_walk();
            any_preorder(Child::Ty(region), |node, work| {
                let Child::Ty(ty) = node else { return false };
                let ty = self.resolve(ty);
                match self.shape(ty) {
                    TyShape::Rigid(rigid) if self.rigids[rigid.0 as usize].level > level => {
                        found = Some(Token::Rigid(*rigid));
                    }
                    shape if self.first_visit(ty) => shape.for_each_child(|child| work.push(child)),
                    _ => {}
                }
                found.is_some()
            });
            found
        };
        let escaping: Vec<(Token, Label)> = (self.set_labels(&new).into_iter())
            .filter_map(|label| Some((deeper(label.args[0])?, label)))
            .collect();
        if escaping.is_empty() {
            return new;
        }
        let origin = &self.inclusions.all[edge as usize].origin;
        let span = origin.origin().map(|origin| origin.span);
        let kept = self.retain_sets(&new, |effect, region| {
            !escaping
                .iter()
                .any(|(_, label)| label.effect == effect && self.same(label.args[0], region))
        });
        for (token, label) in escaping {
            let binding = Binding::Row(var, self.row(vec![label], Tail::Closed));
            self.escapes.push(Escape {
                token,
                span,
                binding,
            });
        }
        kept
    }

    /// 公開の呼び出しの終わりで、その呼び出しの関係と、関係を通って入った許しを、残すか捨てる。許しを残すと、
    /// 誤りの文の型に、合わなかった相手の許しが並ぶ。
    pub(super) fn settle_permits(&mut self, succeeded: bool) {
        if succeeded {
            self.permits.trail.clear();
            self.permits.kept = self.inclusions.all.len();
            if self.permits.late.is_empty() {
                return;
            }
            for (call, effects) in std::mem::take(&mut self.permits.late) {
                self.refuse_late(call, effects);
            }
            return;
        }
        self.permits.late.clear();
        while let Some((var, held)) = self.permits.trail.pop() {
            self.row_vars[var.0 as usize].permits = held;
        }
        for edge in &mut self.inclusions.all[self.permits.kept..] {
            (edge.dropped, edge.failed) = (true, true);
        }
        self.permits.kept = self.inclusions.all.len();
    }

    /// 本体を読み終え、領域を決め終えたとして、領域のラベルを流す (docs/spec/types.mdの「許しのラベルを決める」)。
    /// `query`の型が名指す領域は、型の一般さを保つために、決まったものとして扱う。
    pub fn solve_regions(&mut self, query: &[Ty]) -> Vec<Refusal> {
        self.name_regions(query);
        let mut refused = Vec::new();
        for edge in std::mem::take(&mut self.permits.regions) {
            let from =
                self.region_labels(&self.permitted(&self.inclusions.all[edge as usize].from));
            let decided = self.retain_sets(&from, |_, region| self.is_decided(region));
            self.flow(edge, decided, &mut refused);
        }
        self.permits.trail.clear();
        self.keep_undecided();
        let mut merged: Vec<(u32, Refusal)> = Vec::new();
        for (edge, labels) in refused {
            let missing = self.set_labels(&labels);
            if let Some((_, known)) = merged.iter_mut().find(|(other, _)| *other == edge) {
                known.missing.extend(missing);
                continue;
            }
            let known = &self.inclusions.all[edge as usize];
            let refusal = Refusal {
                from: known.from.clone(),
                to: known.to.clone(),
                origin: known.origin.clone(),
                call: known.call,
                missing,
            };
            merged.push((edge, refusal));
        }
        merged.sort_by_key(|(edge, refusal)| (refusal.call.is_none(), *edge));
        merged.into_iter().map(|(_, refusal)| refusal).collect()
    }

    /// 閉じた末尾を開いて読む関数のrow。`opened`は`row`の許しをどれも許す。
    pub(super) fn open_read(&mut self, row: &Row, opened: &Row) {
        let related = self.relate(row, opened, false, None);
        debug_assert!(related.is_ok(), "an opened row takes every permission");
        self.settle_permits(true);
    }
}
