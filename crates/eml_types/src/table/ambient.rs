//! 呼び出し先のrowを今のrowに含める(docs/spec/types.mdの「推論」)。

use super::*;
use crate::MaskIdx;

/// 本体ごとの`mask`の表。等しい`mask`は1つの項目を共有する。
#[derive(Default)]
pub(crate) struct MaskTable {
    items: Vec<Vec<MaskItem>>,
    ids: FxHashMap<Vec<MaskItem>, MaskIdx>,
    /// 呼び出し先と今のrowのエフェクトの集合ごとの`mask`。`mask`はこの2つだけで決まる。
    known: FxHashMap<(EffectSet, EffectSet), Option<MaskIdx>>,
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

impl Table<'_> {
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
        ambient: &Row,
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
        ambient: &Row,
        masks: &mut MaskTable,
    ) -> Result<Option<MaskIdx>, UnifyError> {
        let callee = self.resolve_row(callee);
        if let Tail::Var(var) = callee.tail
            && !self.is_rigid_row(var)
        {
            self.unify_row_unsettled(&callee, ambient)?;
            return Ok(None);
        }
        let read = self.resolve_row(ambient);
        let pairs = self.pairs(&callee, &read);
        let missing = self.missing_from(&callee, &read);
        // 読んだ末尾を使うのは、読んでから初めての束縛である。型引数は今のrowの末尾の変数を含むことがあるので、後に
        // する。末尾を合わせた後の2つのrowは残りを共有するので、型引数が残りを伸ばしても組は変わらない
        self.supply_labels(read.tail, missing)?;
        self.unify_label_args(pairs)?;
        let Tail::Var(rigid) = callee.tail else {
            return Ok(None);
        };
        let mut read = self.resolve_row(ambient);
        match read.tail {
            Tail::Var(open) if open == rigid => {}
            // 今のrowの末尾が`Error`なら、rigidな変数も受け入れる
            Tail::Error => return Ok(None),
            Tail::Var(open) if !self.is_rigid_row(open) => {
                self.bind_row(open, Row::end(Tail::Var(rigid)))?;
                read = self.resolve_row(ambient);
            }
            Tail::Var(_) | Tail::Closed => {
                let name = self.row_vars[rigid.0 as usize].rigid.clone();
                return Err(UnifyError::MissingRowVar(name.unwrap_or_default()));
            }
        }
        // `mask`は、この包含の最後の束縛の後に読んだ集合から作る。前の集合から作ると、足りない項目の`mask`が違う
        // handlerを選ぶ
        debug_assert!(
            {
                let last = self.resolve_row(ambient);
                last.tail == callee.tail && last.effects() == read.effects()
            },
            "a mask is made from the ambient row as it ends in the callee's rigid variable"
        );
        Ok(self.mask(callee.effects(), read.effects(), masks))
    }

    /// 今のrowの解決した末尾`end`に、対にならなかった呼び出し先のラベルを足す。自由な末尾だけが足りないラベルを
    /// 受け取れる。末尾`Error`は受け入れ、診断を出さない(docs/spec/types.mdの「エラーの扱い」)。
    fn supply_labels(&mut self, end: Tail, missing: Labels) -> Result<(), UnifyError> {
        if missing.effects().is_empty() || end == Tail::Error {
            return Ok(());
        }
        match end {
            Tail::Var(var) if !self.is_rigid_row(var) => {
                let rest = Tail::Var(self.fresh_row_var());
                self.bind_row(var, missing.with_tail(rest))?;
                Ok(())
            }
            _ => Err(row::missing(&missing)),
        }
    }

    /// rigidな末尾の手前に余ったラベルの、externでないエフェクト`L`ごとに項目を作る。scoped labelsの対にし方から、
    /// 今のrowの`L`は、呼び出し先が明示した`L`と対になったn個、余ったm個、`e`に当たる分の順に並ぶ。n個を残してm個を
    /// 飛ばすと、呼び出し先から見える`L`のhandlerは呼び出し先のrowの`L`の並びで始まる。項目は正規順に並ぶ。
    /// `IO`の失敗は実行の時点で最も近い`try_io`に届くので、どちらの`IO`に届いても同じであり、`mask`に入れない
    /// (docs/spec/types.mdの「推論」、docs/spec/effects.mdの「健全性」)。
    fn mask(
        &self,
        callee: &EffectSet,
        ambient: &EffectSet,
        masks: &mut MaskTable,
    ) -> Option<MaskIdx> {
        let left = self.context.minus(ambient, callee);
        if left.is_empty() {
            return None;
        }
        let key = (callee.clone(), ambient.clone());
        if let Some(&mask) = masks.known.get(&key) {
            return mask;
        }
        let items: Vec<MaskItem> = left
            .leaves()
            .filter(|leaf| !leaf.facts.external)
            .map(|leaf| MaskItem {
                effect: leaf.effect,
                keep: callee.count(leaf.facts.key),
                skip: leaf.count,
            })
            .collect();
        let mask = (!items.is_empty()).then(|| masks.intern(items));
        masks.known.insert(key, mask);
        mask
    }
}
