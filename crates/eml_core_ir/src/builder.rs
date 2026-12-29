//! 関数のブロックの列を前から組み立てる (docs/spec/core-ir.md)。ブロックは作った順に番号が付く。
//! `switch` の行き先は `switch` を置くときに作り、ラベルのブロックはそこへ向かう辺がすべて出そろってから作るので、
//! 作った順は前向きの辺だけになる。開いたままのブロック (終端のないブロック) は複数持てる。

use std::mem;

use crate::{Block, CoreFn, Rhs, Stmt, StmtKind, Term, TermKind};
use eml_lir::origins::{At, Scope, ScopeId, SourceId};
use eml_lir::{
    Atom, BlockId, Case, CasePattern, FALSE, LayoutId, Loc, Mark, Repr, TRUE, VarId, VarInfo,
    push_var,
};

/// 値の渡し先になる、まだブロックになっていない位置。そこへ向かう開いたままのブロックを集め、ラベルを持つ式を
/// 変換し終えたら `resolve` で扱いを決める。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Label(usize);

struct LabelState {
    /// ラベルをブロックとして置くときに作る引数。向かうブロックが1本なら作らない。
    params: Vec<VarInfo>,
    /// ラベルへ向かう開いたままのブロックと、そこから渡す値と、手放したときの出どころ。ラベルを置くときの`jump`は、
    /// この出どころを持つ。
    pending: Vec<(BlockId, Vec<Atom>, At)>,
    resolved: bool,
}

/// 組み立て中のブロック。`term` が `None` のブロックは開いたままである。
struct Slot {
    params: Vec<VarId>,
    stmts: Vec<Stmt>,
    term: Option<Term>,
}

pub(crate) struct FnBuilder {
    vars: Vec<VarInfo>,
    blocks: Vec<Slot>,
    /// 文を足すブロック。終端を置くか、ラベルへ向かうと `None` になる。
    current: Option<BlockId>,
    labels: Vec<LabelState>,
    /// 足す文と終端の出どころ(docs/spec/lir.mdの「出どころ」)。
    at: At,
    /// この関数に足した、呼び出しかexternの`let`の数。リストのリテラルは、要素を訳したときにそうした文が出たかを
    /// これで見る (docs/spec/core-ir.mdの「変換の規則」)。
    calls: usize,
}

impl FnBuilder {
    /// エントリのブロックを今のブロックにして始める。
    pub(crate) fn new() -> FnBuilder {
        let mut builder = FnBuilder {
            vars: Vec::new(),
            blocks: Vec::new(),
            current: None,
            labels: Vec::new(),
            // 作るのは根のスコープだけで、位置は変換が式に入るときに置く
            at: At::unplaced(ScopeId::ROOT),
            calls: 0,
        };
        let entry = builder.new_block();
        builder.reopen(entry);
        builder
    }

    pub(crate) fn var(&mut self, info: VarInfo) -> VarId {
        push_var(&mut self.vars, info)
    }

    /// `rhs` の結果を新しい変数に束縛する。
    pub(crate) fn bind(&mut self, info: VarInfo, rhs: Rhs) -> VarId {
        let var = self.var(info);
        self.emit(StmtKind::Let { var, rhs });
        var
    }

    /// `rhs`の結果を新しい変数に束縛する。位置`at`があれば、文は今のスコープでその位置を持つ。実行時エラーの位置が
    /// 呼び出しの位置になる(docs/spec/core-ir.mdの「位置」)。
    pub(crate) fn bind_at(&mut self, at: Option<Loc>, info: VarInfo, rhs: Rhs) -> VarId {
        let Some(loc) = at else {
            return self.bind(info, rhs);
        };
        let previous = self.set_at(At::at(loc, self.at.scope));
        let var = self.bind(info, rhs);
        self.set_at(previous);
        var
    }

    /// これから足す文と終端の出どころ。
    pub(crate) fn at(&self) -> At {
        self.at
    }

    /// これから足す文と終端の出どころを`at`にし、前の出どころを返す。
    pub(crate) fn set_at(&mut self, at: At) -> At {
        std::mem::replace(&mut self.at, at)
    }

    pub(crate) fn mark(&self, var: VarId) -> Mark {
        self.vars[var.0 as usize].mark
    }

    pub(crate) fn repr(&self, var: VarId) -> Repr {
        self.vars[var.0 as usize].repr
    }

    /// 関数の引数。エントリのブロックの引数になる。
    pub(crate) fn param(&mut self, info: VarInfo) -> VarId {
        let var = self.var(info);
        self.blocks[BlockId::ENTRY.0 as usize].params.push(var);
        var
    }

    /// これまでにこの関数に足した、呼び出しかexternの`let`の数。
    pub(crate) fn calls(&self) -> usize {
        self.calls
    }

    pub(crate) fn emit(&mut self, kind: StmtKind) {
        if let StmtKind::Let {
            rhs: Rhs::Call { .. } | Rhs::Extern { .. },
            ..
        } = kind
        {
            self.calls += 1;
        }
        let block = self.current.expect("statements go into an open block");
        self.blocks[block.0 as usize]
            .stmts
            .push(Stmt::new(self.at, kind));
    }

    /// 真偽値 `value` で分かれる `switch` で、今のブロックを閉じる。`layout` は `Bool` の配置である。
    /// (`False` の行き先, `True` の行き先) の順に新しいブロックを作って返す。
    pub(crate) fn branch_bool(&mut self, value: Atom, layout: LayoutId) -> (BlockId, BlockId) {
        let (on_false, on_true) = (self.new_block(), self.new_block());
        self.terminate(TermKind::Switch {
            scrutinee: value,
            layout: Some(layout),
            cases: vec![
                Case {
                    patterns: vec![CasePattern::Tag(FALSE)],
                    fields: Vec::new(),
                    target: on_false,
                },
                Case {
                    patterns: vec![CasePattern::Tag(TRUE)],
                    fields: Vec::new(),
                    target: on_true,
                },
            ],
            default: None,
        });
        (on_false, on_true)
    }

    /// 今のブロックを終端で閉じる。
    pub(crate) fn terminate(&mut self, kind: TermKind) {
        let block = self
            .current
            .take()
            .expect("a terminator closes an open block");
        self.blocks[block.0 as usize].term = Some(Term::new(self.at, kind));
    }

    /// 開いたままの新しいブロックを置く。今のブロックは変えない。`switch` の行き先に使う。
    pub(crate) fn new_block(&mut self) -> BlockId {
        self.blocks.push(Slot {
            params: Vec::new(),
            stmts: Vec::new(),
            term: None,
        });
        BlockId(self.blocks.len() as u32 - 1)
    }

    /// 開いたままのブロックに戻り、今のブロックにする。
    pub(crate) fn reopen(&mut self, block: BlockId) {
        debug_assert!(
            self.current.is_none(),
            "the current block is closed or handed to a label first"
        );
        debug_assert!(
            self.blocks[block.0 as usize].term.is_none(),
            "only an open block is reopened"
        );
        self.current = Some(block);
    }

    /// 今のブロックを開いたまま手放す。後で `reopen` で戻る。値をそのまま調べる文脈が、値の分からないブロックを
    /// 集めるのに使う。
    pub(crate) fn suspend(&mut self) -> BlockId {
        self.current
            .take()
            .expect("only an open block is suspended")
    }

    pub(crate) fn new_label(&mut self, params: Vec<VarInfo>) -> Label {
        self.labels.push(LabelState {
            params,
            pending: Vec::new(),
            resolved: false,
        });
        Label(self.labels.len() - 1)
    }

    /// 今のブロックを、`args` を渡して `label` へ向かうブロックにする。ブロックは開いたままで、`resolve` が扱いを
    /// 決めるまで終端を持たない。
    pub(crate) fn jump(&mut self, label: Label, args: Vec<Atom>) {
        let state = &mut self.labels[label.0];
        debug_assert!(!state.resolved, "no jump reaches a resolved label");
        debug_assert_eq!(
            state.params.len(),
            args.len(),
            "a jump passes one value per parameter"
        );
        let block = self.current.take().expect("a jump leaves an open block");
        state.pending.push((block, args, self.at));
    }

    /// ラベルへ向かうブロックの数で扱いを決め、ラベルの引数の値を返す (docs/spec/core-ir.md)。
    /// 0 本なら `None` で、今のブロックはない。1 本ならそのブロックに戻り、引数はそのブロックが渡す値になる。2 本以上
    /// なら各ブロックを `jump` で閉じ、ラベルを引数のあるブロックとして置いて今のブロックにする。
    pub(crate) fn resolve(&mut self, label: Label) -> Option<Vec<Atom>> {
        let state = &mut self.labels[label.0];
        state.resolved = true;
        let mut pending = mem::take(&mut state.pending);
        match pending.len() {
            0 => None,
            1 => {
                let (block, args, _) = pending.pop().expect("one block");
                self.reopen(block);
                Some(args)
            }
            _ => Some(self.place(label, pending)),
        }
    }

    fn place(&mut self, label: Label, pending: Vec<(BlockId, Vec<Atom>, At)>) -> Vec<Atom> {
        let target = self.new_block();
        for (block, args, at) in pending {
            self.blocks[block.0 as usize].term =
                Some(Term::new(at, TermKind::Jump { target, args }));
        }
        let params: Vec<VarId> = mem::take(&mut self.labels[label.0].params)
            .into_iter()
            .map(|info| self.var(info))
            .collect();
        let atoms = params.iter().map(|&param| Atom::Var(param)).collect();
        self.blocks[target.0 as usize].params = params;
        self.reopen(target);
        atoms
    }

    /// 文がなく `return p` だけのブロック `b(p)` への `jump b(a)` を `return a` にし、すべての `jump` が変わった `b` を
    /// 消す。番号の大きいブロックから見るので、`return` に変わったブロックが次に消せる形になっても、同じ1回のループで
    /// 消える。消したブロックを詰めて、番号を振り直す。末尾呼び出しはここでは作らず、縮約に任せる (docs/spec/core-ir.md)。
    /// 印の互換は推移的でないので、`a` が定数か、`a` の印が `p` の印と同じときだけ変える
    /// (docs/spec/lir.md の「Kind の印」、docs/spec/core-ir.md の「変換の規則」)。
    /// `internal` は内部の関数の印 (`CoreFn::internal`) である。作る関数は一様な位置を持たない。一様な位置を
    /// 持つ関数は、呼ぶ側が`split`を付ける。関数は`root`を根のソースに持つスコープだけを表に持つ。ソースは呼ぶ側が
    /// 決める (docs/spec/core-ir.mdの「位置」、docs/spec/lir.mdの「出どころ」)。`return`に変えた`jump`は、`jump`の
    /// 出どころを保つ。
    pub(crate) fn finish(
        self,
        name: String,
        internal: bool,
        yields: bool,
        ret: Repr,
        ret_mark: Mark,
        root: SourceId,
    ) -> CoreFn {
        debug_assert!(
            self.labels.iter().all(|label| label.pending.is_empty()),
            "every label is resolved"
        );
        let mut blocks: Vec<Slot> = self.blocks;
        let mut jumps_into: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
        for (index, slot) in blocks.iter().enumerate() {
            if let Some(TermKind::Jump { target, args: _ }) =
                slot.term.as_ref().map(|term| &term.kind)
            {
                jumps_into[target.0 as usize].push(index);
            }
        }
        let mut removed = vec![false; blocks.len()];
        for index in (1..blocks.len()).rev() {
            let slot = &blocks[index];
            let param = match (slot.term.as_ref().map(|term| &term.kind), &slot.params[..]) {
                (Some(TermKind::Return(Atom::Var(value))), &[param])
                    if slot.stmts.is_empty() && *value == param =>
                {
                    param
                }
                _ => continue,
            };
            let mark = self.vars[param.0 as usize].mark;
            let mut kept = false;
            for &source in &jumps_into[index] {
                let Some(TermKind::Jump { target: _, args }) =
                    blocks[source].term.as_ref().map(|term| &term.kind)
                else {
                    unreachable!("the source jumps into the forwarded block");
                };
                let [value] = args[..] else {
                    unreachable!("a jump passes one value per parameter");
                };
                let forwards = match value {
                    Atom::Var(var) => self.vars[var.0 as usize].mark == mark,
                    Atom::Int(_)
                    | Atom::Float(_)
                    | Atom::Unit
                    | Atom::Tag(_)
                    | Atom::Fn(_)
                    | Atom::Mask(_) => true,
                };
                if forwards {
                    let term = blocks[source].term.as_mut().expect("the source is closed");
                    term.kind = TermKind::Return(value);
                } else {
                    kept = true;
                }
            }
            removed[index] = !kept;
        }
        let mut renumbered = Vec::with_capacity(blocks.len());
        let mut next = 0;
        for &gone in &removed {
            renumbered.push(BlockId(next));
            if !gone {
                next += 1;
            }
        }
        let blocks = blocks
            .into_iter()
            .zip(removed)
            .filter(|(_, gone)| !gone)
            .map(|(slot, _)| {
                let mut term = slot.term.expect("every block is closed");
                term.kind
                    .for_each_successor_mut(|target| *target = renumbered[target.0 as usize]);
                Block {
                    params: slot.params,
                    stmts: slot.stmts,
                    term,
                }
            })
            .collect();
        let scopes = vec![Scope {
            source: root,
            parent: None,
        }];
        CoreFn {
            name,
            internal,
            split: None,
            yields,
            clause: None,
            vars: self.vars,
            ret,
            ret_mark,
            blocks,
            scopes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `return` だけのブロックへの `jump` を `return` にするのは、実引数が定数か、印が行き先の引数と同じときだけで
    /// ある。この関数の `ret_mark` は `poly` なので、`lin` の `h` を直接返しても互換だが、`h` は転送しない。転送後の
    /// 互換を確かめず、印が同じことだけを条件にする保守的な規則を固定する
    /// (docs/spec/lir.md の「Kind の印」、docs/spec/core-ir.md の「変換の規則」)。
    #[test]
    fn a_jump_is_forwarded_only_when_its_argument_has_the_mark_of_the_parameter() {
        let mut builder = FnBuilder::new();
        let n = builder.param(VarInfo::new("n", Repr::Int, Mark::Unr));
        let same = builder.param(VarInfo::new("s", Repr::TObj, Mark::Poly));
        let other = builder.param(VarInfo::new("h", Repr::TObj, Mark::Lin));
        let label = builder.new_label(vec![VarInfo::new("p", Repr::TObj, Mark::Poly)]);
        let (zero, one, rest) = (
            builder.new_block(),
            builder.new_block(),
            builder.new_block(),
        );
        builder.terminate(TermKind::Switch {
            scrutinee: Atom::Var(n),
            layout: None,
            cases: vec![
                Case {
                    patterns: vec![CasePattern::Int(0)],
                    fields: Vec::new(),
                    target: zero,
                },
                Case {
                    patterns: vec![CasePattern::Int(1)],
                    fields: Vec::new(),
                    target: one,
                },
            ],
            default: Some(rest),
        });
        for (block, arg) in [
            (zero, Atom::Var(same)),
            (one, Atom::Var(other)),
            (rest, Atom::Unit),
        ] {
            builder.reopen(block);
            builder.jump(label, vec![arg]);
        }
        let [param] = builder
            .resolve(label)
            .expect("three blocks jump to the label")[..]
        else {
            unreachable!("the label has one parameter");
        };
        builder.terminate(TermKind::Return(param));
        let function = builder.finish(
            "f".to_string(),
            false,
            false,
            Repr::TObj,
            Mark::Poly,
            SourceId(0),
        );
        let terms: Vec<&TermKind> = function
            .blocks
            .iter()
            .map(|block| &block.term.kind)
            .collect();
        assert_eq!(terms[1], &TermKind::Return(Atom::Var(same)));
        assert!(matches!(terms[2], TermKind::Jump { args, .. } if args == &[Atom::Var(other)]));
        assert_eq!(terms[3], &TermKind::Return(Atom::Unit));
        assert_eq!(
            function.blocks.len(),
            5,
            "the parameter's block stays for `h`"
        );
    }

    fn at(line: u32) -> At {
        At::at(
            eml_lir::Loc {
                file: 0,
                line: std::num::NonZeroU32::new(line).unwrap(),
                column: 1,
            },
            eml_lir::ScopeId::ROOT,
        )
    }

    /// ラベルを置くときの`jump`は、そのブロックを手放したときの出どころを持つ。ラベルの後の文は、置いたときの今の
    /// 出どころを持つ。`return`だけのブロックへの`jump`を`return`に変えても、`jump`の出どころを保つ
    /// (docs/spec/lir.mdの「出どころ」)。
    #[test]
    fn a_jump_to_a_label_keeps_the_origin_of_its_block() {
        let mut builder = FnBuilder::new();
        let n = builder.param(VarInfo::new("n", Repr::Int, Mark::Unr));
        let x = builder.param(VarInfo::new("x", Repr::TObj, Mark::Poly));
        builder.set_at(at(1));
        let (zero, rest) = (builder.new_block(), builder.new_block());
        builder.terminate(TermKind::Switch {
            scrutinee: Atom::Var(n),
            layout: None,
            cases: vec![Case {
                patterns: vec![CasePattern::Int(0)],
                fields: Vec::new(),
                target: zero,
            }],
            default: Some(rest),
        });
        // 値を渡すラベルと、`return`だけのブロックになるラベル
        let join = builder.new_label(Vec::new());
        let exit = builder.new_label(vec![VarInfo::new("p", Repr::TObj, Mark::Poly)]);
        for (block, line) in [(zero, 2), (rest, 3)] {
            builder.reopen(block);
            builder.set_at(at(line));
            builder.jump(join, Vec::new());
        }
        builder.set_at(at(4));
        builder.resolve(join).expect("two blocks jump to the label");
        let (left, right) = (builder.new_block(), builder.new_block());
        builder.terminate(TermKind::Switch {
            scrutinee: Atom::Var(n),
            layout: None,
            cases: vec![Case {
                patterns: vec![CasePattern::Int(1)],
                fields: Vec::new(),
                target: left,
            }],
            default: Some(right),
        });
        for (block, line) in [(left, 5), (right, 6)] {
            builder.reopen(block);
            builder.set_at(at(line));
            builder.jump(exit, vec![Atom::Var(x)]);
        }
        builder.set_at(at(7));
        let [param] = builder.resolve(exit).expect("two blocks jump to the label")[..] else {
            unreachable!("the label has one parameter");
        };
        builder.terminate(TermKind::Return(param));
        let function = builder.finish(
            "f".to_string(),
            false,
            false,
            Repr::TObj,
            Mark::Poly,
            SourceId(0),
        );
        let terms: Vec<(&TermKind, u32)> = function
            .blocks
            .iter()
            .map(|block| {
                (
                    &block.term.kind,
                    block.term.at.loc.map_or(0, |loc| loc.line.get()),
                )
            })
            .collect();
        assert!(matches!(terms[0], (TermKind::Switch { .. }, 1)));
        assert!(matches!(terms[1], (TermKind::Jump { .. }, 2)));
        assert!(matches!(terms[2], (TermKind::Jump { .. }, 3)));
        assert!(matches!(terms[3], (TermKind::Switch { .. }, 4)));
        assert!(matches!(terms[4], (TermKind::Return(_), 5)));
        assert!(matches!(terms[5], (TermKind::Return(_), 6)));
        assert_eq!(terms.len(), 6, "the forwarded block is removed");
    }
}
