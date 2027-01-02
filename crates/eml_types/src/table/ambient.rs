//! 呼び出しの`mask` (docs/spec/types.mdの「推論」)。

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
    /// 解き終えた包含の`mask`。呼び出し先がシグネチャのrow変数で終わるときだけある。ほかの末尾の呼び出し先のラベルは、
    /// 今のrowの最も内側のラベルと対になる (docs/spec/types.mdの「推論」)。
    pub fn call_mask(&self, callee: &Row, ambient: &Row, masks: &mut MaskTable) -> Option<MaskIdx> {
        let Tail::Var(end) = self.resolved_tail(callee) else {
            return None;
        };
        let (callee, ambient) = (self.expand(callee), self.expand(ambient));
        if !self.is_rigid_row(end) || ambient.tail != callee.tail {
            return None;
        }
        self.mask(callee.effects(), ambient.effects(), masks)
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
