//! 集合のラベルと、その領域 (docs/spec/types.mdの「許しのラベルを決める」)。領域を決めるのは型の単一化で、集合のラベル
//! は決めない。本体を読み終えても決まっていない領域は空の領域で、そのラベルは何も求めず、何も許さない。ラベルは、領域が
//! 決まってから許しとして流す (`permit.rs`)。

use super::*;

use crate::effects::share;
use crate::walk::any_preorder;

/// 本体の領域の状態。
#[derive(Default)]
pub(super) struct Regions {
    /// 具体化が作った領域の変数。
    vars: Vec<Ty>,
    /// `:type`で問い合わせた型が名指す変数。`Ref a Int`の`a`のように、どの領域にもなるので、決まった領域として扱う。
    named: Vec<Ty>,
}

impl Table<'_> {
    /// 具体化が作った領域の変数を覚える。
    pub fn wait_region(&mut self, region: Ty) {
        if matches!(self.shape(region), TyShape::Var(_)) {
            self.regions.vars.push(region);
        }
    }

    /// 空の領域。この領域を持つ値はない。そのラベルはどのrowでも許され、rowには書かない (`without_empty`)。一番外側の
    /// 深さの定数なので、どの範囲の型にも入れる。
    pub fn empty_region(&mut self) -> Ty {
        if let Some(region) = self.empty_region {
            return region;
        }
        let linearity = self.fresh_lin_var();
        self.require_lin(Bound::Var(linearity), Bound::Const(Linearity::Unr));
        self.rigids.push(RigidInfo {
            name: "_".to_string(),
            level: 0,
            linearity,
            operation: None,
            region: true,
        });
        let rigid = RigidVar(self.rigids.len() as u32 - 1);
        let region = self.alloc(TyShape::Rigid(rigid));
        self.empty_region = Some(region);
        region
    }

    /// 型の中に空の領域があるか。
    pub fn has_empty_region(&self, ty: Ty) -> bool {
        self.empty_region.is_some_and(|region| {
            let &TyShape::Rigid(rigid) = self.shape(region) else {
                unreachable!("the empty region is a constant")
            };
            self.token_occurs(Token::Rigid(rigid), ty)
        })
    }

    /// 解決した`row`から、空の領域のラベルを除く。
    pub(super) fn without_empty(&self, row: Row) -> Row {
        let empty = |arg: Ty| Some(self.resolve(arg)) == self.empty_region;
        if self.empty_region.is_none() || !row.args().iter().any(|&arg| empty(arg)) {
            return row;
        }
        self.retain_sets(&row, |_, arg| !empty(arg))
    }

    /// 解決した`row`の集合のラベルを、エフェクトと領域が`keep`を満たすものに絞る。
    pub(super) fn retain_sets<T: Copy>(
        &self,
        row: &EffectRow<Ty, T>,
        keep: impl Fn(EffectId, Ty) -> bool,
    ) -> EffectRow<Ty, T> {
        let mut effects = row.effects().clone();
        let mut args = Vec::with_capacity(row.args().len());
        let mut start = 0;
        for leaf in row.effects().parametric() {
            let own = &row.args()[start..][..leaf.args()];
            start += own.len();
            if !leaf.facts.is_set() {
                args.extend(own);
                continue;
            }
            let before = args.len();
            args.extend(own.iter().copied().filter(|&arg| keep(leaf.effect, arg)));
            let kept = args.len() - before;
            if kept != own.len() {
                effects = self.context.with_count(&effects, leaf, kept as u32);
            }
        }
        EffectRow::new(effects, share(args), row.tail)
    }

    /// `region`が決まっていない領域か。
    pub fn undecided(&self, region: Ty) -> bool {
        matches!(self.shape(region), TyShape::Var(_)) && !self.is_named(region)
    }

    fn is_named(&self, region: Ty) -> bool {
        let mut named = self.regions.named.iter();
        named.any(|&own| self.resolve(own) == self.resolve(region))
    }

    /// `types`が名指す決まっていない変数。領域を決めない集合のラベルの型引数は数えない。
    fn named_vars(&self, types: &[Ty]) -> Vec<Ty> {
        let _walk = self.start_walk();
        let mut vars = Vec::new();
        for &ty in types {
            any_preorder(Child::Ty(ty), |node, work| {
                match node {
                    Child::Row(row) => {
                        let row = self.retain_sets(&self.expand(row), |_, _| false);
                        work.extend(row.args().iter().map(|&arg| Child::Ty(arg)));
                    }
                    Child::Ty(ty) => {
                        let ty = self.resolve(ty);
                        if self.first_visit(ty) {
                            match self.shape(ty) {
                                TyShape::Var(_) => vars.push(ty),
                                shape => shape.for_each_child(|child| work.push(child)),
                            }
                        }
                    }
                }
                false
            });
        }
        vars
    }

    fn same_label(&self, a: &Label, b: &Label) -> bool {
        a.effect == b.effect && self.same(a.args[0], b.args[0])
    }

    pub(super) fn has_open(&self, labels: &[Label]) -> bool {
        labels.iter().any(|label| self.undecided(label.args[0]))
    }

    /// `row`に、束縛した末尾の先も含めて、`holds`を満たす集合のラベルがあるか。
    fn any_set(&self, row: &Row, mut holds: impl FnMut(EffectId, Ty) -> bool) -> bool {
        let row = self.resolve_row(row);
        let mut start = 0;
        row.effects().parametric().any(|leaf| {
            let args = &row.args()[start..][..leaf.args()];
            start += args.len();
            leaf.facts.is_set() && args.iter().any(|&region| holds(leaf.effect, region))
        })
    }

    /// `row`に、`effect`の領域`region`のラベルがあるか。
    fn holds_set(&self, row: &Row, effect: EffectId, region: Ty) -> bool {
        self.any_set(row, |other, own| other == effect && self.same(region, own))
    }

    /// `row`が誤りの跡のために`effect`のどのラベルも持つか。領域が誤りの跡のラベルはどの領域とも合い(`unmatched`)、誤り
    /// の跡で終わるrowはどのラベルも持つ。
    fn absorbs_sets(&self, row: &Row, effect: EffectId) -> bool {
        let error = |region| matches!(self.shape(region), TyShape::Error);
        self.any_set(row, |other, own| other == effect && error(own))
            || self.resolved_tail(row) == Tail::Error
    }

    /// 問い合わせの型`query`が名指す領域を覚える。
    pub(super) fn name_regions(&mut self, query: &[Ty]) {
        self.regions.named = self.named_vars(query);
    }

    /// 決まった領域の変数を忘れる。残すのは、`close_regions`が空の領域にするものだけである。
    pub(super) fn keep_undecided(&mut self) {
        let mut vars = std::mem::take(&mut self.regions.vars);
        vars.retain(|&region| self.undecided(region));
        self.regions.vars = vars;
    }

    /// 決まっていない領域を空の領域にする。
    pub fn close_regions(&mut self) {
        // 許しはもう流したので、後から決まった領域のラベルは流れない。報告した領域だけが、誤りの跡になっている
        debug_assert!(
            (self.regions.vars.iter())
                .all(|&region| self.undecided(region)
                    || matches!(self.shape(region), TyShape::Error)),
            "no region is decided after the permissions of the regions are carried"
        );
        for region in std::mem::take(&mut self.regions.vars) {
            if self.undecided(region) {
                let empty = self.empty_region();
                let unified = self.unify(region, empty);
                debug_assert!(unified.is_ok(), "an undecided region takes the empty one");
            }
        }
    }

    /// `row`の決まっていない領域。領域の足りない所を1つ報告した後は、同じ領域は誤りの跡なので入らない。
    pub fn undecided_regions(&self, row: &Row) -> Vec<Ty> {
        let mut regions: Vec<Ty> = Vec::new();
        for label in self.set_labels(&self.resolve_row(row)) {
            let region = self.resolve(label.args[0]);
            if self.undecided(region) && !regions.contains(&region) {
                regions.push(region);
            }
        }
        regions
    }

    /// `a`にあって`b`にない集合のラベル。領域の決まっていないラベルは、空の領域になれるので数えない。
    pub fn absent_set_labels(&self, a: &Row, b: &Row) -> Vec<Label> {
        let mut absent = self.decided_labels(&self.resolve_row(a));
        absent.retain(|label| {
            !self.holds_set(b, label.effect, label.args[0]) && !self.absorbs_sets(b, label.effect)
        });
        absent
    }

    /// 領域`region`が決まっているか。誤りの跡と空の領域は、どのrowも持つ。
    pub(super) fn is_decided(&self, region: Ty) -> bool {
        match self.shape(region) {
            TyShape::Var(_) => self.is_named(region),
            TyShape::Error => false,
            _ => Some(self.resolve(region)) != self.empty_region,
        }
    }

    /// 領域の決まった集合のラベルを、同じものを1つにまとめて返す。
    fn decided_labels<T>(&self, labels: &EffectRow<Ty, T>) -> Vec<Label> {
        let mut decided: Vec<Label> = Vec::new();
        for label in self.set_labels(labels) {
            if self.is_decided(label.args[0])
                && !decided.iter().any(|own| self.same_label(own, &label))
            {
                decided.push(label);
            }
        }
        decided
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::context::test_context;

    /// 領域の番号。0から2は決まった領域、3から5は変数である。
    const DECIDED: usize = 3;
    const VARS: usize = 3;
    const TAILS: usize = 3;

    /// row。集合のラベルの領域、ふつうのラベル`Ask`の型引数、末尾のrow変数の番号、型引数のないラベル`Tick`の数を持つ。
    #[derive(Debug, Clone, PartialEq)]
    struct Side(Vec<usize>, Vec<Arg>, Option<usize>, usize);

    /// `Ask`の型引数。
    #[derive(Debug, Clone, PartialEq)]
    enum Arg {
        Region(usize),
        /// このrowを持つ関数型。
        Function(Side),
    }

    #[derive(Debug, Clone)]
    enum Constraint {
        /// 本体を読む間にした、2つのrowの単一化。
        Equal(Side, Side),
        Include(Side, Side),
        /// 本体を読む間に、引数の型が変数を領域に決める。
        Decide(usize, usize),
    }

    /// 規則の手順の1で決まるもの。`class`は領域ごとの等しい領域のうち一番小さい番号、`asks`はrow変数ごとの`Ask`の
    /// 型引数、`ticks`はrow変数ごとの`Tick`の数である。
    struct Solved {
        inclusions: Vec<(Side, Side)>,
        class: Vec<usize>,
        asks: [Vec<Arg>; TAILS],
        ticks: [usize; TAILS],
    }

    impl Solved {
        /// 2つの領域を等しくする。決まった領域どうしなら偽である。
        fn merge(&mut self, a: usize, b: usize) -> bool {
            let (a, b) = (self.class[a], self.class[b]);
            let (keep, gone) = (a.min(b), a.max(b));
            for own in self.class.iter_mut().filter(|own| **own == gone) {
                *own = keep;
            }
            keep == gone || gone >= DECIDED
        }

        fn asks(&self, side: &Side) -> Vec<Arg> {
            let reached = side.2.iter().flat_map(|&tail| &self.asks[tail]);
            side.1.iter().chain(reached).cloned().collect()
        }

        fn ticks(&self, side: &Side) -> usize {
            side.3 + side.2.map_or(0, |tail| self.ticks[tail])
        }

        /// 包含を1つたどり、対になった型引数を等しくする。`Some(false)`は解のない組、`None`は答えない組である。
        fn include(&mut self, from: &Side, to: &Side) -> Option<bool> {
            let (asked, allowed) = (self.asks(from), self.asks(to));
            for pair in asked.iter().zip(&allowed) {
                match pair {
                    (Arg::Region(a), Arg::Region(b)) => {
                        if !self.merge(*a, *b) {
                            return Some(false);
                        }
                    }
                    (Arg::Function(a), Arg::Function(b)) => {
                        for both in [(a, b), (b, a)].map(|(a, b)| (a.clone(), b.clone())) {
                            if !self.inclusions.contains(&both) {
                                self.inclusions.push(both);
                            }
                        }
                    }
                    (Arg::Region(region), _) | (_, Arg::Region(region)) => {
                        // 変数を関数型にする組は、領域の番号では書けない
                        return (self.class[*region] < DECIDED).then_some(false);
                    }
                }
            }
            if let Some(missing) = asked.get(allowed.len()..).filter(|own| !own.is_empty()) {
                match to.2 {
                    Some(tail) if from.2 != to.2 => self.asks[tail].extend_from_slice(missing),
                    _ => return Some(false),
                }
            }
            let missing = self.ticks(from).saturating_sub(self.ticks(to));
            if missing > 0 {
                match to.2 {
                    Some(tail) if from.2 != to.2 => self.ticks[tail] += missing,
                    _ => return Some(false),
                }
            }
            // ここまで育つ組には、有限の解がない
            let asks = self.asks.iter().map(Vec::len).chain(self.ticks);
            Some(asks.max() <= Some(60) && self.inclusions.len() <= 400)
        }

        /// row変数が、自分のラベルの型引数の中に現れるか。
        fn is_infinite(&self) -> bool {
            fn below(arg: &Arg, found: &mut BTreeSet<usize>) {
                if let Arg::Function(Side(_, asks, tail, _)) = arg {
                    found.extend(tail);
                    asks.iter().for_each(|ask| below(ask, found));
                }
            }
            let mut reach = self.asks.each_ref().map(|asks| {
                let mut found = BTreeSet::new();
                asks.iter().for_each(|ask| below(ask, &mut found));
                found
            });
            for _ in 0..TAILS {
                let step = reach.clone();
                for found in &mut reach {
                    let more: Vec<usize> = found
                        .iter()
                        .flat_map(|&tail| &step[tail])
                        .copied()
                        .collect();
                    found.extend(more);
                }
            }
            reach
                .iter()
                .enumerate()
                .any(|(tail, found)| found.contains(&tail))
        }
    }

    /// 組が規則 (docs/spec/types.mdの「許しのラベルを決める」) を満たすか。表を使わず、規則の手順を番号の集合の上に
    /// 書いたものである。領域の変数が関数型になる組には答えない。
    fn fits(system: &[Constraint]) -> Option<bool> {
        let mut solved = Solved {
            inclusions: Vec::new(),
            class: (0..DECIDED + VARS).collect(),
            asks: Default::default(),
            ticks: [0; TAILS],
        };
        let mut clash = false;
        for constraint in system {
            match constraint {
                Constraint::Equal(a, b) => {
                    let both = [(a, b), (b, a)].map(|(a, b)| (a.clone(), b.clone()));
                    solved.inclusions.extend(both);
                }
                Constraint::Include(a, b) => solved.inclusions.push((a.clone(), b.clone())),
                Constraint::Decide(var, region) => clash |= !solved.merge(*var, *region),
            }
        }
        if clash {
            return Some(false);
        }
        // 1. ふつうのラベルを流し、対の型引数を合わせる
        loop {
            let state = |solved: &Solved| {
                let asks = (solved.asks.clone(), solved.ticks);
                (asks, solved.class.clone(), solved.inclusions.len())
            };
            let before = state(&solved);
            let mut at = 0;
            while let Some((from, to)) = solved.inclusions.get(at).cloned() {
                if !solved.include(&from, &to)? {
                    return Some(false);
                }
                at += 1;
            }
            if before == state(&solved) {
                break;
            }
        }
        if solved.is_infinite() {
            return Some(false);
        }
        // 2. 決まった領域のラベルだけが残る
        let Solved {
            inclusions, class, ..
        } = solved;
        let mut sets: [BTreeSet<usize>; TAILS] = Default::default();
        let whole = |sets: &[BTreeSet<usize>; TAILS], side: &Side| {
            let own = side.0.iter().map(|&label| class[label]);
            let mut whole: BTreeSet<usize> = own.filter(|&region| region < DECIDED).collect();
            whole.extend(side.2.iter().flat_map(|&tail| &sets[tail]));
            whole
        };
        // 3. 決まった領域のラベルを流す
        loop {
            let before = sets.clone();
            for (from, to) in &inclusions {
                if let Some(tail) = to.2 {
                    let absent = &whole(&sets, from) - &whole(&sets, to);
                    sets[tail].extend(absent);
                }
            }
            if before == sets {
                break;
            }
        }
        // 4. すべての包含を確かめる
        let included = |(from, to): &(Side, Side)| whole(&sets, from).is_subset(&whole(&sets, to));
        Some(inclusions.iter().all(included))
    }

    /// 組の番号を、表の型とrow変数にしたもの。
    struct Names {
        regions: Vec<Ty>,
        tails: [Tail; TAILS],
        effects: [EffectId; 3],
    }

    impl Names {
        fn row(&self, table: &mut Table, Side(sets, asks, tail, ticks): &Side) -> Row {
            let [set, ask, tick] = self.effects;
            let set = |&region: &usize| Label {
                effect: set,
                args: vec![self.regions[region]],
            };
            let mut labels: Vec<Label> = sets.iter().map(set).collect();
            for arg in asks {
                let arg = match arg {
                    Arg::Region(region) => self.regions[*region],
                    Arg::Function(side) => {
                        let row = self.row(table, side);
                        let (unit, int) = (table.unit, table.int);
                        table.function(unit, row, int)
                    }
                };
                labels.push(Label {
                    effect: ask,
                    args: vec![arg],
                });
            }
            labels.extend(std::iter::repeat_n(Label::plain(tick), *ticks));
            table.row(labels, tail.map_or(Tail::Closed, |tail| self.tails[tail]))
        }
    }

    /// 表が組を通すか。本体の検査 (`solve_inclusions`と`check_uses`) と同じ順に手順を呼ぶ。組に変数がなければ、表
    /// にも領域の変数を作らない。
    fn accepts(context: &Context, effects: [EffectId; 3], system: &[Constraint]) -> bool {
        let mut table = Table::new(context);
        let mu = table.fresh_lin_var();
        let decided = ["a", "b", "c"].map(|name| table.fresh_region_rigid(name, mu).0);
        let mut regions = decided.to_vec();
        if names_variables(system) {
            for _ in 0..VARS {
                let region = table.fresh_var();
                table.wait_region(region);
                regions.push(region);
            }
        }
        let names = Names {
            tails: [(); TAILS].map(|()| Tail::Var(table.fresh_row_var())),
            regions,
            effects,
        };
        let (mut uses, mut ambients) = (Vec::new(), Vec::new());
        for (at, constraint) in system.iter().enumerate() {
            let held = match constraint {
                Constraint::Equal(a, b) => {
                    let (a, b) = (names.row(&mut table, a), names.row(&mut table, b));
                    let (unit, int) = (table.unit, table.int);
                    let pair = [&a, &b].map(|row| table.function(unit, row.clone(), int));
                    uses.push(Use::Fit(pair[0], pair[1]));
                    table.unify_row(&a, &b)
                }
                Constraint::Include(a, b) => {
                    let (a, b) = (names.row(&mut table, a), names.row(&mut table, b));
                    uses.push(Use::Call(a.clone(), b.clone()));
                    ambients.push(b.clone());
                    table.include(&a, &b, Some(at as u32))
                }
                Constraint::Decide(var, region) => {
                    table.unify(names.regions[*var], names.regions[*region])
                }
            };
            if held.is_err() {
                return false;
            }
        }
        table.run_deferred();
        table.end_rows();
        let refusals = table.solve_regions(&[]);
        table.close_rows(&ambients, &FxHashSet::default());
        table.close_regions();
        if !refusals.is_empty() || !table.late_failures().is_empty() {
            return false;
        }
        assert!(!table.failed, "{system:?}");
        let module = eml_hir::ModuleId::from_raw(u32::MAX.into());
        assert!(table.uses_hold(&uses, module), "{system:?}");
        for &region in &names.regions {
            let empty = Some(table.resolve(region)) == table.empty_region;
            let named = decided.iter().any(|&own| table.same(own, region));
            assert!(empty != named, "{system:?}");
        }
        true
    }

    fn names_variables(system: &[Constraint]) -> bool {
        fn names(Side(sets, asks, ..): &Side) -> bool {
            sets.iter().any(|&region| region >= DECIDED)
                || asks.iter().any(|arg| match arg {
                    Arg::Region(region) => *region >= DECIDED,
                    Arg::Function(side) => names(side),
                })
        }
        system.iter().any(|constraint| match constraint {
            Constraint::Equal(a, b) | Constraint::Include(a, b) => names(a) || names(b),
            Constraint::Decide(..) => true,
        })
    }

    /// 制約の順を回したものと、逆にしたもの。
    fn orders(system: &[Constraint]) -> Vec<Vec<Constraint>> {
        let turned = (0..system.len()).map(|count| {
            let mut order = system.to_vec();
            order.rotate_left(count);
            order
        });
        let back = system.iter().rev().cloned().collect();
        turned.chain([back]).collect()
    }

    /// 集合のラベルの並びと、等式の向きを逆にした制約。`Ask`の並びは、どれが対になるかを決めるので変えない。
    fn mirrored(system: &[Constraint]) -> Vec<Constraint> {
        fn turn(Side(sets, asks, tail, ticks): &Side) -> Side {
            let asks = asks.iter().map(|arg| match arg {
                Arg::Region(region) => Arg::Region(*region),
                Arg::Function(side) => Arg::Function(turn(side)),
            });
            let sets = sets.iter().rev().copied().collect();
            Side(sets, asks.collect(), *tail, *ticks)
        }
        let mirror = |constraint: &Constraint| match constraint {
            Constraint::Equal(a, b) => Constraint::Equal(turn(b), turn(a)),
            Constraint::Include(a, b) => Constraint::Include(turn(a), turn(b)),
            Constraint::Decide(label, region) => Constraint::Decide(*label, *region),
        };
        system.iter().map(mirror).collect()
    }

    /// 乱数の組。
    struct Random(u64);

    impl Random {
        fn pick(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 33) as usize % n
        }

        /// 領域の番号が`regions`、`Tick`の数が`ticks`より小さいrow。型引数の中のrowは`depth`段まで入る。
        fn side(&mut self, regions: usize, ticks: usize, depth: usize) -> Side {
            let mut sets: Vec<usize> = (0..self.pick(3)).map(|_| self.pick(regions)).collect();
            sets.sort_unstable();
            sets.dedup();
            let asks = (0..[0, 0, 1, 1, 2, 3][self.pick(6)])
                .map(|_| {
                    if depth == 0 || self.pick(2) == 0 {
                        // 型引数は、そのrowの項目の領域を名指すことが多い
                        let own = sets.last().filter(|_| self.pick(2) == 0);
                        Arg::Region(own.copied().unwrap_or_else(|| self.pick(regions)))
                    } else {
                        Arg::Function(self.side(regions, ticks, depth - 1))
                    }
                })
                .collect();
            let tail = self.pick(TAILS + 1).checked_sub(1);
            Side(sets, asks, tail, self.pick(ticks))
        }

        fn system(&mut self) -> Vec<Constraint> {
            let regions = DECIDED + if self.pick(3) == 0 { 0 } else { VARS };
            let depth = self.pick(3);
            // `Tick`のない組も半分残す。`Tick`だけが足りない組で断ると、ほかの理由で断るべき所を見ない
            let ticks = 1 + 2 * self.pick(2);
            let side = |random: &mut Random| random.side(regions, ticks, depth);
            (0..2 + self.pick(3))
                .map(|_| match self.pick(6) {
                    0 if regions > DECIDED => {
                        Constraint::Decide(DECIDED + self.pick(VARS), self.pick(DECIDED))
                    }
                    1 | 2 => Constraint::Equal(side(self), side(self)),
                    _ => Constraint::Include(side(self), side(self)),
                })
                .collect()
        }
    }

    /// 変数とrow変数を共有する制約の組を表が通すのは、規則 (`fits`) を満たすときちょうどである。制約の順とラベルの並び
    /// は答えを変えず、通した組では、後に回したどの関係も失われていない。
    #[test]
    fn a_row_decides_no_region_in_every_order() {
        // 1つ目を、型引数を持つexternのエフェクトにする
        let mut context = test_context();
        let effects = [context.cell(), context.ask(), context.tick()];
        context.permit(effects[0]);
        let side = |sets: &[usize], asks: &[Arg], tail| Side(sets.to_vec(), asks.to_vec(), tail, 0);
        let ticks = |ticks, tail| Side(Vec::new(), Vec::new(), tail, ticks);
        let function = |side| Arg::Function(side);
        let include = Constraint::Include;
        let alone = include(side(&[], &[], Some(0)), side(&[], &[], None));
        let [zero, three] = [0, 3].map(|region| [Arg::Region(region)]);
        let reached = [0, 1].map(|at| [function(side(&[at], &[], Some(at)))]);
        let chosen = [
            // `Ask`の型引数が3を0に決めるので、row変数0には何も入らない
            vec![
                include(side(&[0], &zero, None), side(&[3], &three, Some(0))),
                alone.clone(),
            ],
            // 同じことを決める`Ask`が、row変数1を通って届く
            vec![
                include(side(&[0], &zero, None), side(&[], &[], Some(1))),
                include(side(&[], &[], Some(1)), side(&[3], &three, Some(0))),
                alone,
            ],
            // 互いを含む2つのrowに、集合のラベルが上限より多く重なる
            vec![
                include(side(&[5, 1], &[], Some(0)), side(&[], &[], Some(1))),
                Constraint::Decide(3, 1),
                include(side(&[0], &[], Some(1)), side(&[], &[], Some(0))),
            ],
            // 領域の変数がなく始まり、集合のラベルを持つ2つのrowが、ラベルの型引数の中で初めて出会う
            vec![
                include(side(&[], &reached[0], None), side(&[], &[], Some(2))),
                include(side(&[], &reached[1], None), side(&[], &[], Some(2))),
            ],
            // row変数0に後から入る`Tick`が、2つの包含を続けて通る。本体を読み終えてから運ぶ
            vec![
                include(ticks(0, Some(0)), ticks(0, Some(1))),
                include(ticks(0, Some(1)), ticks(0, Some(2))),
                include(ticks(1, None), ticks(0, Some(0))),
            ],
        ];
        assert!(chosen.iter().all(|system| fits(system) == Some(true)));
        let mut random = Random(0x2545_f491_4f6c_dd1d);
        let random = std::iter::repeat_with(|| random.system());
        let answered = chosen
            .into_iter()
            .chain(random)
            .filter_map(|system| Some((fits(&system)?, system)));
        let mut counts = [0; 2];
        for (expected, system) in answered.take(SYSTEMS) {
            counts[usize::from(expected)] += 1;
            for order in orders(&system) {
                for order in [mirrored(&order), order] {
                    assert_eq!(accepts(&context, effects, &order), expected, "{order:?}");
                }
            }
        }
        assert!(
            counts.iter().all(|&count| count > SYSTEMS / 20),
            "{counts:?}"
        );
    }

    const SYSTEMS: usize = 4_000;
}
