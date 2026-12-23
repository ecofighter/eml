//! 範囲を持つ定数の深さ (docs/spec/types.mdの「範囲の外へ出る閉包」)。`var`の地点のエフェクト、領域の定数、節の操作の
//! 型変数とrow変数は、どれもその範囲の中の深さを持つ。推論の変数を束縛するとき、束縛する型かrowをoccursの検査と
//! 一緒にたどる。変数より深い束縛のない変数は変数の深さまで下げ、変数より深い定数は脱出として記録する。束縛は
//! `bind_var`と`bind_row`の2つだけなので、範囲の外から見える型はどれも、この走査を通って範囲の中の定数を受け取る。
//! rowとラベルも同じ走査で束縛する。`add_labels`、`Tails`の末尾の場合、`extend_to_rigid`は`bind_row`を通る。
//!
//! 走査は、複合の型の節点ごとに覚え書きのcap(`Table::caps`)を持ち、下の深さの上限を覚える。重みは次のとおりである。
//! 深さlの未束縛の変数は`2l + 1`、深さlの範囲を持つ定数(rigidな型変数、rigidなrow変数、`var`の地点のエフェクト)は
//! `2l`、ほかは0である。深さLの束縛する変数の重みはK = `2L + 1`とする。
//! 走査はcapがK未満の節点を飛ばし、ほかには印を付け、capを`OPEN`にして降り、`Leave`で子の結果の最大を書く。
//!
//! 飛ばしは次の不変条件Iに頼る。閉路のない表で、capが`OPEN`未満のどの節点Nについても、Nの下に今あるか後で届く、
//! 未束縛の変数と範囲を持つ定数の重みは、Nのcap以下である。
//!
//! 1. 飛ばしは正しい。capがK未満なら、下には束縛する変数も、下げる変数も、外へ出る定数もない
//! 2. capがKに等しい節点の下にも、下げる変数と外へ出る定数はなく、降りて見つかりうるのは束縛する変数だけである。
//!    変数を下げ定数を見つける仕事は、同じ深さの節点に降りなくても完全である。今はそこへも降りるので、occursの
//!    検査は正確である
//! 3. 束縛はIを保つ。束縛する前に型を歩き、外へ出る定数は`escape_checked`が`Error`に置き換えるので、束縛した型の
//!    下はK以下になる。束縛した変数の上の節点のcapは、その変数の重み以上である
//! 4. 深さは上がらない。変数の深さは作るときに決まり、それを変えるのは束縛の走査だけで、下げる向きにだけ変える
//! 5. `run_heap`の地点の`?h`は、地点の範囲の深さ、つまり今より1つ深い深さで作る。`Shape::instantiate`が作った直後に
//!    `path`が深くする。`instantiate`は作るだけなので、そのとき作った未束縛の変数には、どの束縛もまだ届いていない。
//!    `deepen_for_region`は、`?h`がその具体化で作った未束縛の変数であることをどのビルドでも確かめる。そのため
//!    `?h`の重みは、`open_region`が単一化する領域の定数をすでに覆い、上のどのcapも範囲を数えている。範囲が開くまで、何も`?h`を
//!    束縛せず下げてもいけない。そうなっていれば、単一化が脱出を記録して領域が定数を失うので、`open_region`は
//!    どのビルドでも止める(docs/spec/types.mdの「`run_heap`の適用」)
//! 6. 定数の深さは、それを数えるcapができる前に決まる。rigidな変数は作るときに決まり、`var`の地点のエフェクトは
//!    `scope_effect`が範囲の最初の文で1度決める。それより前に走査がそのエフェクトの重みを読んでいれば、
//!    `scope_effect`はどのビルドでも止める(`EffectLevel`)
//! 7. `Occurs`で止まった走査は`OPEN`を残す。`OPEN`はどのKより上と読むので、次の走査はまた降りる。下げた変数の
//!    深さと、終えた節点のcapは正しいまま残る

use crate::kind::Span;
use crate::walk::{PostOrder, Step, any_preorder};

use super::unify::Meet;
use super::*;

/// 束縛する変数と、束縛しようとした型かrow。
#[derive(Debug, Clone)]
pub(crate) enum Binding {
    Ty(TyVar, Ty),
    Row(RowVar, Row),
}

impl Binding {
    pub(super) fn ty(self) -> Ty {
        let Binding::Ty(_, ty) = self else {
            unreachable!("the binding was made for a type variable")
        };
        ty
    }

    pub(super) fn row(self) -> Row {
        let Binding::Row(_, row) = self else {
            unreachable!("the binding was made for a row variable")
        };
        row
    }
}

/// 束縛の走査が見つけた脱出。`span`は、そのとき表に置いてあった由来の位置で、ないこともある。
#[derive(Debug, Clone)]
pub(crate) struct Escape {
    pub token: Token,
    pub span: Option<Span>,
    pub binding: Binding,
}

/// capの覚え書きの、まだ歩いていない節点の値。
pub(super) const UNKNOWN: u64 = u64::MAX;
/// capの覚え書きの、走査が降りている途中の節点の値。どの束縛する変数の重みより上と読む。
pub(super) const OPEN: u64 = u64::MAX - 1;

/// エフェクトの深さ。`Scoped`は`var`の地点のエフェクトで、その範囲の中の深さを持つ。`Weighed`は、束縛の走査が
/// 範囲を持たないエフェクトとして重みを読んだものである。
#[derive(Debug, Clone, Copy)]
pub(super) enum EffectLevel {
    Scoped(u32),
    Weighed,
}

/// 深さ`level`の、保っていない未束縛の変数の重み。束縛する変数の重みでもある。
fn var_weight(level: u32) -> u64 {
    2 * u64::from(level) + 1
}

/// 深さ`level`の範囲を持つ定数の重み。同じ深さの変数より軽いので、その深さの束縛する変数は定数を脱出としない。
fn constant_weight(level: u32) -> u64 {
    2 * u64::from(level)
}

/// 束縛の走査の1つの節点か、束縛するrowそのもの(`node`が`None`)の途中。`child`は次に見る子の番号、`row`は今
/// たどっているrowの位置、`max`はここまでの子の結果の最大である。
#[derive(Clone, Copy)]
struct Frame<'t> {
    node: Option<Ty>,
    child: usize,
    row: Option<RowCursor<'t>>,
    max: u64,
}

/// rowの中の位置。`slot`が0ならラベルのエフェクト、1からはそのラベルの型引数である。
#[derive(Clone, Copy)]
struct RowCursor<'t> {
    row: &'t Row,
    label: usize,
    slot: usize,
}

impl<'t> RowCursor<'t> {
    fn new(row: &'t Row) -> RowCursor<'t> {
        RowCursor {
            row,
            label: 0,
            slot: 0,
        }
    }
}

/// 子を見た結果。`Entered`は、子に降りるフレームを積んだことである。
enum Visit {
    Weight(u64),
    Entered,
}

/// 束縛の走査の状態。`binder`がoccursの検査で探す変数、`level`がその変数の深さ、`weight`がその重みKである。
struct LevelWalk<'t, 'c, 'm> {
    table: &'t Table<'c>,
    caps: &'m mut [u64],
    binder: &'t Binding,
    level: u32,
    weight: u64,
    escaped: Vec<Token>,
    frames: Vec<Frame<'t>>,
}

impl<'t> LevelWalk<'t, '_, '_> {
    fn escape(&mut self, token: Token) {
        if !self.escaped.contains(&token) {
            self.escaped.push(token);
        }
    }

    /// 束縛する型かrowを歩き、束縛する変数に出会えば`Occurs`を返す。歩いた複合の節点のcapは`Leave`で書く。
    fn run(&mut self) -> Result<(), UnifyError> {
        match self.binder {
            Binding::Ty(_, ty) => {
                if let Visit::Weight(_) = self.visit(*ty)? {
                    return Ok(());
                }
            }
            Binding::Row(_, row) => self.frames.push(Frame {
                node: None,
                child: 0,
                row: Some(RowCursor::new(row)),
                max: 0,
            }),
        }
        while let Some(&frame) = self.frames.last() {
            self.step(frame)?;
        }
        Ok(())
    }

    /// 一番上のフレームの次の子を1つ見る。子がなければフレームを降ろし、capを書いて親に結果を渡す。
    fn step(&mut self, mut frame: Frame<'t>) -> Result<(), UnifyError> {
        let next = if frame.row.is_some() {
            self.row_next(&mut frame)?
        } else {
            let shape = frame
                .node
                .and_then(|node| self.table.shapes[node.0 as usize].child(frame.child));
            frame.child += 1;
            match shape {
                Some(Child::Ty(ty)) => Some(ty),
                Some(Child::Row(row)) => {
                    frame.row = Some(RowCursor::new(row));
                    None
                }
                None => {
                    self.frames.pop();
                    if let Some(node) = frame.node {
                        self.caps[node.0 as usize] = frame.max;
                    }
                    self.merge(frame.max);
                    return Ok(());
                }
            }
        };
        *self.frames.last_mut().expect("the frame being stepped") = frame;
        if let Some(ty) = next
            && let Visit::Weight(weight) = self.visit(ty)?
        {
            self.merge(weight);
        }
        Ok(())
    }

    fn merge(&mut self, weight: u64) {
        if let Some(top) = self.frames.last_mut() {
            top.max = top.max.max(weight);
        }
    }

    /// `frame`のrowの次の型引数を返す。エフェクトと末尾の重みは`frame.max`に足す。束縛した末尾は、capにかかわらず
    /// ループでたどる。rowは節点でなくcapを持たないので、rowの末尾だけの閉路はいつも束縛で断る。rowを終えたら
    /// `frame.row`を消して`None`を返す。
    fn row_next(&mut self, frame: &mut Frame<'t>) -> Result<Option<Ty>, UnifyError> {
        let table = self.table;
        while let Some(cursor) = &mut frame.row {
            let row: &'t Row = cursor.row;
            if let Some(label) = row.labels.get(cursor.label) {
                let slot = cursor.slot;
                cursor.slot += 1;
                if slot == 0 {
                    let weight = self.effect_weight(label.effect);
                    frame.max = frame.max.max(weight);
                    continue;
                }
                match label.args.get(slot - 1) {
                    Some(&arg) => return Ok(Some(arg)),
                    None => {
                        cursor.label += 1;
                        cursor.slot = 0;
                    }
                }
                continue;
            }
            let weight = match row.tail {
                Tail::Closed | Tail::Error => 0,
                Tail::Var(tail) => {
                    let info = &table.row_vars[tail.0 as usize];
                    if let Some(bound) = &info.binding {
                        *cursor = RowCursor::new(bound);
                        continue;
                    }
                    if matches!(self.binder, Binding::Row(binder, _) if *binder == tail) {
                        return Err(UnifyError::Occurs);
                    }
                    let level = info.level.get();
                    if info.rigid.is_some() {
                        if level > self.level {
                            self.escape(Token::Row(tail));
                        }
                        constant_weight(level)
                    } else {
                        let level = level.min(self.level);
                        info.level.set(level);
                        var_weight(level)
                    }
                }
            };
            frame.max = frame.max.max(weight);
            frame.row = None;
        }
        Ok(None)
    }

    /// エフェクトの重み。まだ深さのないエフェクトは`Weighed`として覚え、その後で`scope_effect`が深さを与えれば
    /// 止める。capを計算した後でエフェクトの深さが決まると、そのcapは定数の重みを数えていないからである。
    fn effect_weight(&mut self, effect: EffectId) -> u64 {
        let level = *self
            .table
            .effect_levels
            .borrow_mut()
            .entry(effect)
            .or_insert(EffectLevel::Weighed);
        match level {
            EffectLevel::Scoped(level) => {
                if level > self.level {
                    self.escape(Token::Effect(effect));
                }
                constant_weight(level)
            }
            EffectLevel::Weighed => 0,
        }
    }

    /// 子の型を見る。葉と飛ばせる節点は重みを返し、降りる節点はフレームを積む。
    fn visit(&mut self, ty: Ty) -> Result<Visit, UnifyError> {
        let table = self.table;
        let ty = table.resolve(ty);
        match &table.shapes[ty.0 as usize] {
            TyShape::Var(var) => {
                if matches!(self.binder, Binding::Ty(binder, _) if *binder == *var) {
                    return Err(UnifyError::Occurs);
                }
                let info = &table.ty_vars[var.0 as usize];
                let level = info.level.get().min(self.level);
                info.level.set(level);
                Ok(Visit::Weight(var_weight(level)))
            }
            TyShape::Rigid(rigid) => {
                let level = table.rigids[rigid.0 as usize].level;
                if level > self.level {
                    self.escape(Token::Rigid(*rigid));
                }
                Ok(Visit::Weight(constant_weight(level)))
            }
            TyShape::Error => Ok(Visit::Weight(0)),
            TyShape::Con(..) | TyShape::Tuple(_) | TyShape::Fn { .. } => {
                let cap = self.caps[ty.0 as usize];
                // 不変条件Iにより、下の重みはどれもK未満なので、束縛する変数も、下げる変数も、外へ出る定数もない
                if cap < self.weight {
                    return Ok(Visit::Weight(cap));
                }
                // この走査で訪ねた節点。`OPEN`は降りている途中の節点への後ろの辺で、閉路のある表でだけ起きる
                if !table.first_visit(ty) {
                    return Ok(Visit::Weight(if cap == OPEN { 0 } else { cap }));
                }
                self.caps[ty.0 as usize] = OPEN;
                self.frames.push(Frame {
                    node: Some(ty),
                    child: 0,
                    row: None,
                    max: 0,
                });
                Ok(Visit::Entered)
            }
        }
    }
}

impl Table<'_> {
    /// `binding`の束縛を確かめ、実際に束縛する型かrowと、定数を消したかを返す。束縛する変数が中に現れれば`Occurs`を返す。変数より
    /// 深い定数があれば、脱出を記録し、その定数を誤りの跡に置き換えて返す。定数のほかの部分は残すので、推論は続き、
    /// 脱出の後の診断は誤りの跡からは出ない(docs/spec/types.mdの「範囲の外へ出る閉包」)。
    pub(super) fn escape_checked(
        &mut self,
        binding: Binding,
    ) -> Result<(Binding, Meet), UnifyError> {
        let escaped = self.check_binding(&binding)?;
        if escaped.is_empty() {
            return Ok((binding, Meet::Equal));
        }
        let scrubbed = match &binding {
            Binding::Ty(var, ty) => Binding::Ty(*var, self.scrub(*ty, &escaped)),
            Binding::Row(var, row) => Binding::Row(*var, self.scrub_row(row, &escaped)),
        };
        self.record_escapes(escaped, binding);
        Ok((scrubbed, Meet::Scrubbed))
    }

    /// `ty`の中の`tokens`を誤りの跡に置き換える。型の定数は`Error`にする。rowでは、定数を持つラベル (`var`の
    /// エフェクトか、型引数に定数を持つもの) を取り除き、そのrowの末尾を`Tail::Error`にする。末尾が定数のrowも
    /// 同じである。取り除いたラベルの先で起きることは分からないので、範囲の外の呼び出しはそれを足りないエフェクト
    /// として報告しない。残したラベルは報告する。定数を持たない部分は同じ`Ty`のまま使う。
    pub(super) fn scrub(&mut self, ty: Ty, tokens: &[Token]) -> Ty {
        // 覚え書きは代表ごとに置き換えた型を持つ。`None`は下に定数がなく、そのまま使う型である。下る前に`None`を
        // 置くので、閉路のある型でも終わる
        let mut done: FxHashMap<Ty, Option<Ty>> = FxHashMap::default();
        let mut walk = PostOrder::new(self.resolve(ty));
        let mut children = Vec::new();
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(ty) => {
                    if done.contains_key(&ty) {
                        continue;
                    }
                    done.insert(ty, None);
                    // ラベルが定数を持つかは型引数の結果で分かるので、型引数も子にする
                    self.shapes[ty.0 as usize].for_each_child(|child| match child {
                        Child::Ty(child) => children.push(self.resolve(child)),
                        Child::Row(row) => children.extend(
                            self.resolved_labels(row)
                                .flat_map(|label| &label.args)
                                .map(|&arg| self.resolve(arg)),
                        ),
                    });
                    walk.expand(ty, children.drain(..));
                }
                Step::Leave(ty) => {
                    if let Some(shape) = self.scrubbed_shape(ty, tokens, &done) {
                        let scrubbed = match shape {
                            TyShape::Rigid(_) => self.error,
                            shape => self.alloc(shape),
                        };
                        done.insert(ty, Some(scrubbed));
                    }
                }
            }
        }
        let ty = self.resolve(ty);
        done[&ty].unwrap_or(ty)
    }

    /// 代表`ty`が定数を持つなら、子を`done`の結果に替えた形を返す。定数そのものはその形を返し、呼び出し元が
    /// `Error`にする。
    fn scrubbed_shape(
        &self,
        ty: Ty,
        tokens: &[Token],
        done: &FxHashMap<Ty, Option<Ty>>,
    ) -> Option<TyShape> {
        let scrubbed = |ty: Ty| done.get(&self.resolve(ty)).copied().flatten();
        let replaced = |ty: Ty| scrubbed(ty).unwrap_or_else(|| self.resolve(ty));
        let carries = |label: &Label| {
            tokens.contains(&Token::Effect(label.effect))
                || label.args.iter().any(|&arg| scrubbed(arg).is_some())
        };
        let shape = &self.shapes[ty.0 as usize];
        let mut carried =
            matches!(shape, TyShape::Rigid(rigid) if tokens.contains(&Token::Rigid(*rigid)));
        shape.for_each_child(|child| {
            carried |= match child {
                Child::Ty(child) => scrubbed(child).is_some(),
                Child::Row(row) => {
                    matches!(
                        self.resolved_tail(row),
                        Tail::Var(var) if tokens.contains(&Token::Row(var))
                    ) || self.resolved_labels(row).any(carries)
                }
            }
        });
        if !carried {
            return None;
        }
        let row = |row: &Row| self.scrubbed_row(row, tokens, carries);
        Some(match shape {
            TyShape::Con(def, args, rows) => TyShape::Con(
                *def,
                args.iter().map(|&arg| replaced(arg)).collect(),
                rows.iter().map(row).collect(),
            ),
            TyShape::Tuple(elements) => {
                TyShape::Tuple(elements.iter().map(|&element| replaced(element)).collect())
            }
            TyShape::Fn {
                param,
                lin,
                row: effects,
                ret,
            } => TyShape::Fn {
                param: replaced(*param),
                lin: *lin,
                row: row(effects),
                ret: replaced(*ret),
            },
            TyShape::Rigid(rigid) => TyShape::Rigid(*rigid),
            TyShape::Var(_) | TyShape::Error => {
                unreachable!("a resolved variable or an error holds no scoped constant")
            }
        })
    }

    fn scrub_row(&self, row: &Row, tokens: &[Token]) -> Row {
        self.scrubbed_row(row, tokens, |label| {
            tokens.iter().any(|&token| self.label_carries(token, label))
        })
    }

    /// `carries`のラベルを取り除いたrow。残したラベルの型引数は替えない。
    fn scrubbed_row(&self, row: &Row, tokens: &[Token], carries: impl Fn(&Label) -> bool) -> Row {
        let row = self.resolve_row(row);
        let (dropped, labels): (Vec<Label>, Vec<Label>) =
            row.labels.into_iter().partition(|label| carries(label));
        let tail = match row.tail {
            Tail::Var(var) if tokens.contains(&Token::Row(var)) => Tail::Error,
            _ if !dropped.is_empty() => Tail::Error,
            tail => tail,
        };
        Row { labels, tail }
    }

    /// `binding`の束縛を確かめる。束縛する変数が型かrowの中に現れれば`Occurs`を返す。そうでなければ、変数より深い
    /// 変数を下げ、変数より深い定数を返す。
    fn check_binding(&mut self, binding: &Binding) -> Result<Vec<Token>, UnifyError> {
        let level = match *binding {
            Binding::Ty(var, _) => self.ty_vars[var.0 as usize].level.get(),
            Binding::Row(var, _) => self.row_vars[var.0 as usize].level.get(),
        };
        self.caps.resize(self.shapes.len(), UNKNOWN);
        // 走査は`&self`で表を読みながらcapを書くので、覚え書きをその間だけ表から外す
        let mut caps = std::mem::take(&mut self.caps);
        let result = {
            let _marks = self.start_walk();
            let mut walk = LevelWalk {
                table: self,
                caps: &mut caps,
                binder: binding,
                level,
                weight: var_weight(level),
                escaped: Vec::new(),
                frames: Vec::new(),
            };
            walk.run().map(|()| walk.escaped)
        };
        self.caps = caps;
        result
    }

    /// 脱出を記録する。位置は今の由来から取る。単一化を呼ぶ側の位置を、呼ぶ所ごとに渡さずに済む。
    fn record_escapes(&mut self, tokens: Vec<Token>, binding: Binding) {
        let span = self.kind_origin.origin().map(|origin| origin.span);
        self.escapes.extend(tokens.into_iter().map(|token| Escape {
            token,
            span,
            binding: binding.clone(),
        }));
    }

    /// `var`の地点のエフェクトを、今の深さの範囲の定数にする。`var`の範囲の最初の文なので、それより前にこのエフェクトの
    /// 重みを読んだ走査はない。読んでいれば、そのcapはこの定数を数えておらず、飛ばしが脱出を見落とすので、どの
    /// ビルドでも止める。
    pub fn scope_effect(&mut self, effect: EffectId) {
        let level = EffectLevel::Scoped(self.level);
        assert!(
            self.effect_levels.get_mut().insert(effect, level).is_none(),
            "a var's effect gets its level before any walk weighs it"
        );
    }

    /// `run_heap`の具体化の`?h`を、地点の範囲の深さ(今より1つ深い深さ)にする。`made_from`は、具体化の直前の
    /// `ty_var_count`である。`?h`がその後に作った未束縛の変数なら、`?h`は今の`Shape::instantiate`が作った変数で、
    /// `instantiate`は作るだけなので、どの束縛もまだ`?h`に届いていない。そのためcapは`?h`を数えておらず、深くしても
    /// 不変条件Iは崩れない。後に作った節点のcapが`UNKNOWN`であることも確かめる。確かめは`?h`の後に作った節点の
    /// 数だけかかる。
    pub fn deepen_for_region(&mut self, ty: Ty, made_from: usize) {
        let TyShape::Var(var) = self.shapes[ty.0 as usize] else {
            panic!("only a fresh variable is made for a region")
        };
        let info = &self.ty_vars[var.0 as usize];
        assert!(
            var.0 as usize >= made_from && info.binding.is_none(),
            "the region variable is an unbound variable of this instantiation"
        );
        assert!(
            self.caps
                .iter()
                .skip(ty.0 as usize)
                .all(|&cap| cap == UNKNOWN),
            "no bind walk capped a node of this instantiation"
        );
        info.level.set(self.level + 1);
    }

    /// 今までに作った型変数の数。`deepen_for_region`が、`?h`を今の具体化が作ったと確かめるために使う。
    pub fn ty_var_count(&self) -> usize {
        self.ty_vars.len()
    }

    /// `ty`が、今の深さを持つ未束縛の変数か。領域の範囲を開くときの`?h`は、何にも束縛されず下げられていなければ
    /// そうである(docs/spec/types.mdの「`run_heap`の適用」)。
    pub fn awaits_region(&self, ty: Ty) -> bool {
        let TyShape::Var(var) = self.shapes[ty.0 as usize] else {
            return false;
        };
        let info = &self.ty_vars[var.0 as usize];
        info.binding.is_none() && info.level.get() == self.level
    }

    /// 記録した脱出を取り出す。
    pub fn take_escapes(&mut self) -> Vec<Escape> {
        std::mem::take(&mut self.escapes)
    }

    /// 記録した脱出の数。脱出を作らないはずの処理の前後で比べる。
    pub fn escape_count(&self) -> usize {
        self.escapes.len()
    }

    /// `ty`が、型変数の束縛をたどるだけで`binding`の変数に着くか。着けば、その型全体が束縛で決まる。
    pub fn is_bound_by(&self, ty: Ty, binding: &Binding) -> bool {
        let Binding::Ty(binder, _) = binding else {
            return false;
        };
        let mut ty = ty;
        while let TyShape::Var(var) = self.shapes[ty.0 as usize] {
            if var == *binder {
                return true;
            }
            match self.ty_vars[var.0 as usize].binding {
                Some(bound) => ty = bound,
                None => return false,
            }
        }
        false
    }

    /// 束縛をたどりながら`ty`の中を探し、`binding`の変数に出会うか。脱出の診断が、脱出した束縛の変数を型に持つ範囲の
    /// 値や範囲の外の束縛を名指すために使う。変数は誤りの跡に置き換えた型に束縛されているので、型の中身でなく変数
    /// そのものを探す。
    pub fn reaches(&self, ty: Ty, binding: &Binding) -> bool {
        let _marks = self.start_walk();
        // 代表を取らずに束縛の辺をたどる。探すのは変数そのものである
        any_preorder(Child::Ty(ty), |node, work| match node {
            Child::Ty(ty) => {
                if !self.first_visit(ty) {
                    return false;
                }
                let shape = &self.shapes[ty.0 as usize];
                let TyShape::Var(var) = shape else {
                    shape.for_each_child(|child| work.push(child));
                    return false;
                };
                if matches!(binding, Binding::Ty(binder, _) if binder == var) {
                    return true;
                }
                work.extend(self.ty_vars[var.0 as usize].binding.map(Child::Ty));
                false
            }
            Child::Row(row) => {
                for label in &row.labels {
                    work.extend(label.args.iter().map(|&arg| Child::Ty(arg)));
                }
                let Tail::Var(var) = row.tail else {
                    return false;
                };
                if matches!(binding, Binding::Row(binder, _) if *binder == var) {
                    return true;
                }
                work.extend(
                    self.row_vars[var.0 as usize]
                        .binding
                        .as_ref()
                        .map(Child::Row),
                );
                false
            }
        })
    }
}
