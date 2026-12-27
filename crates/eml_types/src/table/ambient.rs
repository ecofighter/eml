//! 呼び出し先のrowを今のrowに含める(docs/spec/types.mdの「推論」)。幅nの1つの今のrowの下でn個の呼び出しを
//! 検査しても、呼び出しの手間が今のrowの幅によらないように、今のrowは解決したラベルと索引を持つ。

use std::collections::BTreeMap;

use super::*;
use crate::MaskIdx;

/// 今のrowと、解決したラベルの索引。
///
/// `labels`は`row`を末尾`end`まで解決したラベルである。`Table::resolved_labels`と違い、別々に読み足した部分のextern
/// のラベルは重なりうる。対にするのは最初の1つだけで、型引数を持たず、`mask`にも入らないので、違いは結果に出ない。rowは束縛のない末尾で
/// だけ伸びるので、`end`が束縛された後は、`end`の先だけを読み足す。読み足すのは、索引を引くたびの始めに
/// `Table::read_ambient`がする。閉路のパスは束縛を書き換えるので、`cuts`が表と違えば初めから読み直す。
pub(crate) struct AmbientRow {
    row: Row,
    labels: Vec<Label>,
    /// エフェクトごとの、`labels`の中の位置。前から順に並ぶ。
    positions: FxHashMap<EffectId, Vec<u32>>,
    /// `labels`が覆う所の末尾。まだ読んでいなければ`None`である。
    end: Option<Tail>,
    /// 索引を読んだときの`Table::cuts`。
    cuts: u64,
    /// rigidな末尾の呼び出し先の`mask`。`mask`を求めるのは、今のrowが呼び出し先と同じrigidな変数で終わるときだけで
    /// ある。rigidな変数は束縛されないので、そのrowはもう伸びず、`mask`は呼び出し先のエフェクトごとのラベルの数だけで
    /// 決まる。切ったrowは`Error`で終わり、`mask`を求めないので、切った後も捨てなくてよい。
    masks: FxHashMap<LabelCounts, Option<MaskIdx>>,
}

/// 呼び出し先のrowの、エフェクトごとのラベルの数。
type LabelCounts = BTreeMap<EffectId, u32>;

impl AmbientRow {
    pub fn new(row: Row) -> AmbientRow {
        AmbientRow {
            row,
            labels: Vec::new(),
            positions: FxHashMap::default(),
            end: None,
            cuts: 0,
            masks: FxHashMap::default(),
        }
    }

    pub fn row(&self) -> &Row {
        &self.row
    }
}

/// 包含の固定点が読み足す呼び出し先のrow。たどるたびに、前に読んだ所の先のラベルだけを読む。
pub(crate) struct CalleeRow {
    /// まだ読んでいない残り。読んだ後は、ラベルのない末尾だけのrowである。
    rest: Row,
    /// 読んだラベルの、エフェクトごとの数。
    counts: FxHashMap<EffectId, usize>,
}

impl CalleeRow {
    pub fn new(row: Row) -> CalleeRow {
        CalleeRow {
            rest: row,
            counts: FxHashMap::default(),
        }
    }
}

/// 本体ごとの`mask`の表。等しい`mask`は1つの項目を共有する。
#[derive(Default)]
pub(crate) struct MaskTable {
    items: Vec<Vec<MaskItem>>,
    ids: FxHashMap<Vec<MaskItem>, MaskIdx>,
}

impl MaskTable {
    fn intern(&mut self, mask: Vec<MaskItem>) -> MaskIdx {
        if let Some(&idx) = self.ids.get(&mask) {
            return idx;
        }
        let idx = MaskIdx(self.items.len() as u32);
        self.items.push(mask.clone());
        self.ids.insert(mask, idx);
        idx
    }

    #[cfg(test)]
    pub fn item(&self, idx: MaskIdx) -> &[MaskItem] {
        &self.items[idx.0 as usize]
    }

    pub fn into_items(self) -> Vec<Vec<MaskItem>> {
        self.items
    }
}

/// 呼び出し先のラベルを今のrowのラベルと対にした結果。`pairs`は左が呼び出し先である。
struct Pairing<'a> {
    pairs: Vec<(&'a Label, &'a Label)>,
    missing: Vec<&'a Label>,
    counts: LabelCounts,
}

impl Table<'_> {
    /// 索引を今の束縛まで読み足し、今のrowの解決した末尾を返す。返した末尾と索引は、次の束縛まで正しい。
    pub fn read_ambient(&self, ambient: &mut AmbientRow) -> Tail {
        let AmbientRow {
            row,
            labels,
            positions,
            end,
            cuts,
            masks: _,
        } = ambient;
        if *cuts != self.cuts {
            labels.clear();
            positions.clear();
            *end = None;
            *cuts = self.cuts;
        }
        let unread = match *end {
            None => &*row,
            Some(Tail::Var(var)) => match &self.row_vars[var.0 as usize].binding {
                Some(bound) => bound,
                None => return Tail::Var(var),
            },
            Some(tail) => return tail,
        };
        for label in self.resolved_labels(unread) {
            positions
                .entry(label.effect)
                .or_default()
                .push(labels.len() as u32);
            labels.push(label.clone());
        }
        let tail = self.resolved_tail(unread);
        *end = Some(tail);
        tail
    }

    /// 呼び出し先のラベルを、今のrowの同じエフェクトのラベルと前から順に対にする(scoped labels)。`ambient`は
    /// 読み足してある。
    fn pair_labels<'a>(&'a self, callee: &'a Row, ambient: &'a AmbientRow) -> Pairing<'a> {
        let mut pairing = Pairing {
            pairs: Vec::new(),
            missing: Vec::new(),
            counts: LabelCounts::new(),
        };
        for label in self.resolved_labels(callee) {
            let count = pairing.counts.entry(label.effect).or_default();
            let place = ambient
                .positions
                .get(&label.effect)
                .and_then(|places| places.get(*count as usize));
            *count += 1;
            match place {
                Some(&place) => pairing.pairs.push((label, &ambient.labels[place as usize])),
                None => pairing.missing.push(label),
            }
        }
        pairing
    }

    /// 呼び出し先のrow`callee`のラベルのうち、今のrow`ambient`に足りないもの。呼び出し先の末尾は見ない。末尾どうしをつなぐと、包含の確かめを先に済ませることに
    /// なるためである(docs/spec/types.mdの「推論」)。
    pub fn missing_from(&self, callee: &Row, ambient: &mut AmbientRow) -> Vec<Label> {
        self.read_ambient(ambient);
        let missing = self.pair_labels(callee, ambient).missing;
        missing.into_iter().cloned().collect()
    }

    /// `callee`を今の束縛まで読み足し、読み足したラベルのうち今のrow`ambient`に足りないものと、`callee`の解決した末尾を
    /// 返す。前に読んだラベルはもう`ambient`にあるとみなすので、足りないラベルを足せなかった呼び出し先は、もう
    /// 読ませてはならない。エフェクトのラベルの数が`limits`を超えたら`None`を返す
    /// (docs/spec/types.mdの「呼び出しの包含を解く」)。
    pub fn newly_missing(
        &self,
        callee: &mut CalleeRow,
        ambient: &mut AmbientRow,
        limits: &FxHashMap<EffectId, usize>,
    ) -> Option<(Vec<Label>, Tail)> {
        self.read_ambient(ambient);
        let mut missing = Vec::new();
        for label in self.resolved_labels(&callee.rest) {
            let count = callee.counts.entry(label.effect).or_default();
            // `resolved_labels`は、読んだ部分ごとにしか、externの2つ目のラベルを落とさない
            if *count > 0 && self.context.is_extern_effect(label.effect) {
                continue;
            }
            if ambient.positions.get(&label.effect).map_or(0, Vec::len) <= *count {
                missing.push(label.clone());
            }
            *count += 1;
            if *count > limits.get(&label.effect).copied().unwrap_or(0) {
                return None;
            }
        }
        let tail = self.resolved_tail(&callee.rest);
        callee.rest = Row {
            labels: Vec::new(),
            tail,
        };
        Some((missing, tail))
    }

    /// 呼び出し先のrow`callee`のエフェクトが、今のrow`ambient`にすべて含まれることを確かめ、その包含の`mask`を返す。
    /// 空の`mask`は`None`である(docs/spec/types.mdの「推論」)。推論用の末尾はそのまま単一化する。ほかの末尾では、
    /// ラベルを対にし、足りないラベルを今のrowの自由な末尾に足してから、対にしたラベルの型引数を単一化する。rigidな
    /// 末尾は束縛できないので、最後に、今のrowの末尾が同じ変数であることを確かめる。末尾が推論中のrow変数なら、
    /// そのrowはまだ伸ばせるので、rigidな変数を末尾として受けさせる(ラムダ本体のように、今のrowを推論している途中で
    /// 呼び出すときのため)。閉じた末尾か、別のrigidな変数なら含まれないので`MissingRowVar`にする。末尾が`Error`の
    /// 呼び出し先は、閉じた末尾と同じく、既知のラベルだけを今のrowに含める。
    pub fn include_callee(
        &mut self,
        callee: &Row,
        ambient: &mut AmbientRow,
        masks: &mut MaskTable,
    ) -> Result<Option<MaskIdx>, UnifyError> {
        debug_assert!(
            self.classes.trail.is_empty(),
            "a unification inside another"
        );
        let included = self.include_unsettled(callee, ambient, masks);
        self.settle(included)
    }

    /// `include_callee`の本体。型引数の単一化の後で失敗しても類を戻せるよう、`settle`は呼び出しの終わりに1度だけする。
    fn include_unsettled(
        &mut self,
        callee: &Row,
        ambient: &mut AmbientRow,
        masks: &mut MaskTable,
    ) -> Result<Option<MaskIdx>, UnifyError> {
        let tail = self.resolved_tail(callee);
        if let Tail::Var(var) = tail
            && !self.is_rigid_row(var)
        {
            self.unify_row_unsettled(callee, &ambient.row)?;
            return Ok(None);
        }
        let end = self.read_ambient(ambient);
        let Pairing {
            pairs,
            missing,
            counts,
        } = self.pair_labels(callee, ambient);
        // 型引数のない組は単一化する所がない
        let pairs: Vec<(Label, Label)> = pairs
            .into_iter()
            .filter(|(left, _)| !left.args.is_empty())
            .map(|(left, right)| (left.clone(), right.clone()))
            .collect();
        let missing = missing.into_iter().cloned().collect();
        // 読んだ末尾を使うのは、読んでから初めての束縛である。型引数は今のrowの末尾の変数を含むことがあるので、後に
        // する。末尾を合わせた後の2つのrowは残りを共有するので、型引数が残りを伸ばしても組は変わらない
        self.supply_labels(end, missing)?;
        self.unify_label_args(pairs)?;
        let Tail::Var(rigid) = tail else {
            return Ok(None);
        };
        match self.read_ambient(ambient) {
            Tail::Var(open) if open == rigid => {}
            // 今のrowの末尾が`Error`なら、rigidな変数も受け入れる
            Tail::Error => return Ok(None),
            Tail::Var(open) if !self.is_rigid_row(open) => {
                self.bind_row(
                    open,
                    Row {
                        labels: Vec::new(),
                        tail: Tail::Var(rigid),
                    },
                )?;
            }
            Tail::Var(_) | Tail::Closed => {
                let name = self.row_vars[rigid.0 as usize].rigid.clone();
                return Err(UnifyError::MissingRowVar(name.unwrap_or_default()));
            }
        }
        debug_assert!(
            {
                let read = ambient.labels.len();
                self.read_ambient(ambient) == tail && ambient.labels.len() == read
            },
            "a row that has a mask ends in the callee's rigid variable"
        );
        if let Some(&mask) = ambient.masks.get(&counts) {
            return Ok(mask);
        }
        let items = self.mask(&counts, ambient);
        let mask = (!items.is_empty()).then(|| masks.intern(items));
        ambient.masks.insert(counts, mask);
        Ok(mask)
    }

    /// 今のrowの解決した末尾`end`に、対にならなかった呼び出し先のラベルを足す。自由な末尾だけが足りないラベルを
    /// 受け取れる。末尾`Error`は受け入れ、診断を出さない(docs/spec/types.mdの「エラーの扱い」)。
    fn supply_labels(&mut self, end: Tail, missing: Vec<Label>) -> Result<(), UnifyError> {
        if missing.is_empty() || end == Tail::Error {
            return Ok(());
        }
        match end {
            Tail::Var(var) if !self.is_rigid_row(var) => {
                let rest = Tail::Var(self.fresh_row_var());
                self.bind_row(
                    var,
                    Row {
                        labels: missing,
                        tail: rest,
                    },
                )?;
                Ok(())
            }
            _ => Err(row::missing(&missing)),
        }
    }

    /// rigidな末尾の手前に余ったラベルの、externでないエフェクト`L`ごとに項目を作る。scoped labelsの対にし方から、
    /// 今のrowの`L`は、呼び出し先が明示した`L`と対になったn個、余ったm個、`e`に当たる分の順に並ぶ。n個を残してm個を
    /// 飛ばすと、呼び出し先から見える`L`のhandlerは呼び出し先のrowの`L`の並びで始まる。項目は、余った`L`が初めて
    /// 現れる順に並ぶ。`IO`の失敗は実行の時点で最も近い`try_io`に届くので、どちらの`IO`に届いても同じであり、`mask`に
    /// 入れない(docs/spec/types.mdの「推論」、docs/spec/effects.mdの「健全性」)。
    fn mask(&self, counts: &LabelCounts, ambient: &AmbientRow) -> Vec<MaskItem> {
        let mut mask = Vec::new();
        for (place, label) in ambient.labels.iter().enumerate() {
            let effect = label.effect;
            let places = &ambient.positions[&effect];
            let keep = counts.get(&effect).copied().unwrap_or(0);
            let first_left = places.get(keep as usize) == Some(&(place as u32));
            if first_left && !self.context.is_extern_effect(effect) {
                mask.push(MaskItem {
                    effect,
                    keep,
                    skip: places.len() as u32 - keep,
                });
            }
        }
        mask
    }
}
