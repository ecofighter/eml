//! 演算子の列を fixity の表で木に組み直す (docs/spec/expressions.md の「演算子の列と単項マイナス」)。

use eml_diagnostics::{Diagnostic, FileId, Label, TextRange, TextSize};
use eml_extern::FloatBits;
use eml_syntax::ast::{self, OpSeqElement};

use super::expr::BodyLowering;
use super::{NameKind, NameUse, ambiguous, unresolved};
use crate::codes;
use crate::def_map::{NameRef, Resolved};
use crate::hir::{ExprId, ExprKind, Literal, Res, ValueItem};
use crate::item_tree::Fixity;

enum Piece {
    Operand(ast::Expr),
    Operator(Operator),
}

/// 列の中の演算子。名前は組み直す前に1回だけ引き、組み直しの fixity と `binary` の呼ぶ先が同じ結果を使う。
struct Operator {
    text: String,
    range: TextRange,
    resolved: Resolved<ValueItem>,
    fixity: Fixity,
}

struct Cursor {
    pieces: Vec<Piece>,
    pos: usize,
    /// 列の終わり。欠けた被演算子の位置に使う。
    end: TextSize,
}

impl Cursor {
    /// `at` の部品が演算子なら、その演算子。
    fn operator(&self, at: usize) -> Option<&Operator> {
        match self.pieces.get(at) {
            Some(Piece::Operator(operator)) => Some(operator),
            Some(Piece::Operand(..)) | None => None,
        }
    }
}

/// 組み直した演算子の木。葉は部品の位置で、被演算子はまだ下ろしていない。木を組んでから下ろすのは、呼び出しの頭を
/// 被演算子より先に作り、番号を後順にするためである (docs/spec/modules.md の「本体の番号」)。
enum Tree {
    Operand(usize),
    Missing(TextRange),
    /// 前置の `-` とその範囲。
    Negate(TextRange, Box<Tree>),
    /// 演算子の部品の位置と、2つの被演算子。
    Binary(usize, Box<Tree>, Box<Tree>),
    /// 同じ優先順位で結合しない並び (E1006)。被演算子は下ろして名前の誤りを報告し、全体を `Missing` にする。
    Conflict(Box<Tree>, Box<Tree>),
}

/// 同じ優先順位で結合しない2つの演算子の E1006。式とパターンの組み直しが同じ文言にする。
pub(super) fn non_associative(
    file: FileId,
    previous: &str,
    text: &str,
    range: TextRange,
) -> Diagnostic {
    Diagnostic::error(
        codes::NON_ASSOCIATIVE_OPERATORS,
        format!("`{previous}` and `{text}` cannot be combined without parentheses"),
        Label::new(file, range, "use parentheses to group the operators"),
    )
}

/// 単項の `-` は Haskell と同じく、優先順位 6 の `negate` として組み直す。
pub(super) const NEGATE_PRECEDENCE: u8 = 6;

impl BodyLowering<'_> {
    pub(super) fn lower_op_seq(&mut self, seq: &ast::OpSeq) -> ExprId {
        let range = seq.range();
        let mut pieces = Vec::new();
        let mut undecided = Vec::new();
        for element in seq.elements() {
            match element {
                OpSeqElement::Operand(expr) => pieces.push(Piece::Operand(expr)),
                OpSeqElement::Operator(token) => {
                    let text = token.text().to_string();
                    let op_range = token.text_range();
                    let resolved = self.items.value(NameRef::Plain(&text));
                    match self.items.fixity_of(&resolved) {
                        Some(fixity) => pieces.push(Piece::Operator(Operator {
                            text,
                            range: op_range,
                            resolved,
                            fixity,
                        })),
                        None => undecided.push((text, op_range, resolved)),
                    }
                }
            }
        }
        if !undecided.is_empty() {
            for (text, op_range, resolved) in &undecided {
                self.report_undecided(text, *op_range, resolved);
            }
            // 組まない列でも、被演算子の中の名前は引いて誤りを報告する
            for piece in pieces {
                if let Piece::Operand(expr) = piece {
                    let expr_range = expr.range();
                    self.lower_expr(Some(expr), expr_range);
                }
            }
            return self.alloc(ExprKind::Missing, range);
        }
        let mut cursor = Cursor {
            pieces,
            pos: 0,
            end: range.end(),
        };
        let tree = self.climb(&mut cursor, 0, None);
        self.lower_tree(&tree, &cursor.pieces)
    }

    fn lower_tree(&mut self, tree: &Tree, pieces: &[Piece]) -> ExprId {
        match tree {
            Tree::Operand(at) => {
                let Piece::Operand(expr) = &pieces[*at] else {
                    unreachable!("a leaf is an operand");
                };
                self.lower_expr(Some(expr.clone()), expr.range())
            }
            Tree::Missing(range) => self.alloc(ExprKind::Missing, *range),
            Tree::Negate(minus, operand) => self.negate(*minus, operand, pieces),
            Tree::Binary(at, lhs, rhs) => {
                let Piece::Operator(operator) = &pieces[*at] else {
                    unreachable!("a binary node is at an operator");
                };
                self.binary(
                    &operator.text,
                    operator.range,
                    operator.resolved.clone(),
                    |lowering| lowering.lower_tree(lhs, pieces),
                    |lowering| lowering.lower_tree(rhs, pieces),
                )
            }
            Tree::Conflict(lhs, rhs) => {
                let lhs = self.lower_tree(lhs, pieces);
                let rhs = self.lower_tree(rhs, pieces);
                let whole = self.exprs[lhs].range.cover(self.exprs[rhs].range);
                self.alloc(ExprKind::Missing, whole)
            }
        }
    }

    /// 前置の `-`。数のリテラルそのものには負の数のリテラルとして1つにまとめる。`negate` の呼び出しにしないのは、
    /// `Panic` を起こさない定数にするため (docs/spec/expressions.md の「演算子の列と単項マイナス」)。
    fn negate(&mut self, minus: TextRange, operand: &Tree, pieces: &[Piece]) -> ExprId {
        if let Tree::Operand(at) = operand
            && let Piece::Operand(ast::Expr::Literal(literal)) = &pieces[*at]
        {
            let whole = minus.cover(literal.range());
            match literal.value() {
                Some(ast::LiteralValue::Int(n)) => {
                    return self.alloc(ExprKind::Literal(Literal::Int(-n)), whole);
                }
                Some(ast::LiteralValue::Float(x)) => {
                    let negated = Literal::Float(FloatBits::new(-x));
                    return self.alloc(ExprKind::Literal(negated), whole);
                }
                Some(ast::LiteralValue::Byte(_)) => {
                    self.negative_byte_literal(whole);
                    return self.alloc(ExprKind::Missing, whole);
                }
                _ => {}
            }
        }
        let callee = self.alloc(
            ExprKind::Path(Res::Item(ValueItem::Method(self.lang.negate))),
            minus,
        );
        let operand = self.lower_tree(operand, pieces);
        let whole = minus.cover(self.exprs[operand].range);
        self.alloc(
            ExprKind::Call {
                callee,
                args: vec![operand],
            },
            whole,
        )
    }

    /// `previous` は直前に組んだ演算子、または囲む演算子の部品の位置である。同じ優先順位で結合しない並びを見つけるために
    /// 使う。
    fn climb(
        &mut self,
        cursor: &mut Cursor,
        min_precedence: u8,
        mut previous: Option<usize>,
    ) -> Tree {
        let mut lhs = self.operand(cursor, min_precedence);
        // fixity は名前が解決した先の定義に付く (docs/spec/declarations.md の「fixity」)
        while let Some(fixity) = cursor.operator(cursor.pos).map(|operator| operator.fixity) {
            if fixity.precedence < min_precedence {
                break;
            }
            let at = cursor.pos;
            cursor.pos += 1;
            let rhs = self.climb(cursor, fixity.right_min(), Some(at));
            let operator = cursor.operator(at).expect("`at` is an operator");
            lhs = match previous.and_then(|previous| cursor.operator(previous)) {
                Some(before) if before.fixity.conflicts_with(fixity) => {
                    self.diagnostics.push(non_associative(
                        self.file,
                        &before.text,
                        &operator.text,
                        operator.range,
                    ));
                    // 組み方が決まらないので、型の誤りを連鎖させないように式全体を Missing にする
                    Tree::Conflict(Box::new(lhs), Box::new(rhs))
                }
                _ => Tree::Binary(at, Box::new(lhs), Box::new(rhs)),
            };
            previous = Some(at);
        }
        lhs
    }

    fn operand(&mut self, cursor: &mut Cursor, min_precedence: u8) -> Tree {
        match cursor.pieces.get(cursor.pos) {
            Some(Piece::Operator(operator)) if operator.text == "-" => {
                let range = operator.range;
                cursor.pos += 1;
                if min_precedence > NEGATE_PRECEDENCE {
                    self.diagnostics.push(Diagnostic::error(
                        codes::NON_ASSOCIATIVE_OPERATORS,
                        "a prefix `-` cannot appear here without parentheses",
                        Label::new(self.file, range, "put the negation in parentheses"),
                    ));
                }
                let operand = self.climb(cursor, NEGATE_PRECEDENCE + 1, None);
                Tree::Negate(range, Box::new(operand))
            }
            Some(Piece::Operand(_)) => {
                cursor.pos += 1;
                Tree::Operand(cursor.pos - 1)
            }
            // 欠けた被演算子はパーサが報告済み
            Some(Piece::Operator(operator)) => Tree::Missing(operator.range),
            None => Tree::Missing(TextRange::empty(cursor.end)),
        }
    }

    /// `resolved` は `op` を値の名前として引いた結果である。呼ぶ側が fixity を求めるのに引いた結果を渡し、
    /// 同じトークンを引き直さない。
    pub(super) fn binary(
        &mut self,
        op: &str,
        op_range: TextRange,
        resolved: Resolved<ValueItem>,
        lhs: impl FnOnce(&mut Self) -> ExprId,
        rhs: impl FnOnce(&mut Self) -> ExprId,
    ) -> ExprId {
        // 解決した先が Prelude の `&&` か `||` のときだけ、短絡評価にするため `if` に脱糖する。
        // ユーザーの定義は Prelude の演算子を隠すので、`&&` を定義すれば普通の呼び出しになる
        // (docs/spec/declarations.md の「fixity」)。ノードは後順に作る。呼び出しの頭は被演算子より先、`if` の
        // 枝は書いた順である (docs/spec/modules.md の「本体の番号」)
        let res = match resolved {
            Resolved::Found(ValueItem::Function(id)) if id == self.lang.and => {
                let condition = lhs(self);
                let then_branch = rhs(self);
                let otherwise = self.alloc(
                    ExprKind::Path(Res::Item(ValueItem::Constructor(self.lang.false_ctor))),
                    op_range,
                );
                let range = self.exprs[condition]
                    .range
                    .cover(self.exprs[then_branch].range);
                return self.alloc(
                    ExprKind::If {
                        condition,
                        then_branch,
                        else_branch: Some(otherwise),
                    },
                    range,
                );
            }
            Resolved::Found(ValueItem::Function(id)) if id == self.lang.or => {
                let condition = lhs(self);
                let then = self.alloc(
                    ExprKind::Path(Res::Item(ValueItem::Constructor(self.lang.true_ctor))),
                    op_range,
                );
                let else_branch = rhs(self);
                let range = self.exprs[condition]
                    .range
                    .cover(self.exprs[else_branch].range);
                return self.alloc(
                    ExprKind::If {
                        condition,
                        then_branch: then,
                        else_branch: Some(else_branch),
                    },
                    range,
                );
            }
            Resolved::Found(item) => Some(Res::Item(item)),
            other => {
                self.diagnostics.extend(unresolved(
                    &self.items,
                    self.file,
                    NameKind::Operator,
                    &NameUse::plain(op, op_range),
                    other,
                ));
                None
            }
        };
        let callee = match res {
            Some(res) => self.alloc(ExprKind::Path(res), op_range),
            None => self.alloc(ExprKind::Missing, op_range),
        };
        let lhs = lhs(self);
        let rhs = rhs(self);
        let range = self.exprs[lhs].range.cover(self.exprs[rhs].range);
        self.alloc(
            ExprKind::Call {
                callee,
                args: vec![lhs, rhs],
            },
            range,
        )
    }

    /// 曖昧な演算子と壊れた import から来た演算子は、fixity が決まらない (`Resolver::fixity_of` が `None`)。既定の
    /// `infixl 9` で組むと E1006 や E1023 が連鎖しうるので、そうした演算子を含む演算子の列、セクション、中置のパターンは、
    /// 組まずに誤りにする。曖昧な演算子はここで E1028 を出し、壊れた import の演算子は import で報告済みなので何も
    /// 出さない (docs/implementation/architecture.md の「名前解決の回復」)。
    pub(super) fn report_undecided(
        &mut self,
        op: &str,
        op_range: TextRange,
        resolved: &Resolved<ValueItem>,
    ) {
        if let Resolved::Ambiguous(imports) = resolved {
            let at = NameUse::plain(op, op_range);
            self.diagnostics.push(ambiguous(self.file, &at, imports));
        }
    }
}
