//! 分解の森。`switch`のcase、`unpack`、構造体の`unbox`が束縛したフィールドを、分解した値の子とする森である。変数は関数の
//! 中で1回だけ定義される(R5)ので、関数に1つの表で足りる。Perceusとreuseのパスが使う(docs/spec/lir.mdの「親、スロット、
//! 持ち主」、「組の選び方」)。
//!
//! 変数には行きがけの順の番号を付ける。値を分解して束縛した変数は、その値の番号に続く1つの区間になるので、部分木への
//! 問いは番号の区間への問いになる。

use crate::{Atom, CasePattern, Ctor, LirFn, StmtKind, TermKind, VarId};

/// フィールドの変数の出どころ。分解した値(親)、コンストラクタ、位置(スロット)である。
#[derive(Clone, Copy)]
pub(crate) struct Origin {
    pub value: VarId,
    pub ctor: Ctor,
    pub slot: usize,
}

pub(crate) struct Splits {
    origins: Vec<Option<Origin>>,
    place: Vec<u32>,
    /// 部分木の変数の数。自分を含む
    size: Vec<u32>,
    /// 番号から変数を引く
    vars: Vec<VarId>,
}

impl Splits {
    pub fn new(function: &LirFn) -> Splits {
        let count = function.vars.len();
        let mut origins = vec![None; count];
        // 定義は使いを支配し、辺は番号の大きいブロックへ向かう(R2、R5)ので、親は子より先に並ぶ
        let mut fields: Vec<(VarId, VarId)> = Vec::new();
        let mut bind = |value: VarId, ctor: Ctor, slot: usize, field: VarId| {
            origins[field.0 as usize] = Some(Origin { value, ctor, slot });
            fields.push((value, field));
        };
        for block in &function.blocks {
            for stmt in &block.stmts {
                match &stmt.kind {
                    StmtKind::Unpack {
                        value,
                        ctor,
                        fields,
                    } => {
                        for (slot, field) in fields.bound() {
                            bind(*value, *ctor, slot, field);
                        }
                    }
                    StmtKind::UnboxStruct {
                        value,
                        ctor,
                        fields,
                    } => {
                        for (slot, field) in fields.iter().enumerate() {
                            if let Some(field) = *field {
                                bind(*value, *ctor, slot, field);
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let TermKind::Switch {
                scrutinee: Atom::Var(value),
                layout,
                cases,
                default: _,
            } = &block.term.kind
            {
                for case in cases {
                    if let [CasePattern::Tag(tag)] = case.patterns[..]
                        && !case.fields.is_empty()
                    {
                        // タグの`switch`はいつも配置を持つ(docs/spec/lir.mdの「データの配置」)。持たないIRを黙って
                        // 飛ばすと`release`が抜けるので、止める
                        let layout = layout.expect("a switch with tag cases has a layout");
                        for (slot, &field) in case.fields.iter().enumerate() {
                            bind(*value, Ctor { layout, tag }, slot, field);
                        }
                    }
                }
            }
        }
        let mut size = vec![1; count];
        for &(value, field) in fields.iter().rev() {
            size[value.0 as usize] += size[field.0 as usize];
        }
        let mut place = vec![0; count];
        let mut next = 0;
        for var in 0..count {
            if origins[var].is_none() {
                place[var] = next;
                next += size[var];
            }
        }
        // 親の区間のうち、まだ子に渡していない最初の番号
        let mut free: Vec<u32> = place.iter().map(|&place| place + 1).collect();
        for &(value, field) in &fields {
            let at = free[value.0 as usize];
            free[value.0 as usize] += size[field.0 as usize];
            place[field.0 as usize] = at;
            free[field.0 as usize] = at + 1;
        }
        let mut vars = vec![VarId(0); count];
        for (var, &place) in place.iter().enumerate() {
            vars[place as usize] = VarId(var as u32);
        }
        Splits {
            origins,
            place,
            size,
            vars,
        }
    }

    pub fn origin(&self, var: VarId) -> Option<Origin> {
        self.origins[var.0 as usize]
    }

    pub fn place(&self, var: VarId) -> u32 {
        self.place[var.0 as usize]
    }

    /// 部分木の区間の終わり。この番号は区間に入らない
    pub fn end(&self, var: VarId) -> u32 {
        self.place(var) + self.size[var.0 as usize]
    }

    pub fn var(&self, place: u32) -> VarId {
        self.vars[place as usize]
    }
}
