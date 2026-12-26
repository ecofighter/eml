//! 範囲を持つ定数の深さ (docs/spec/types.mdの「範囲の外へ出る閉包」)。`var`の地点のエフェクト、領域の定数、節の操作の
//! 型変数とrow変数は、どれもその範囲の中の深さを持つ。推論の変数を束縛するとき、束縛する型かrowをoccursの検査と
//! 一緒にたどる。変数より深い束縛のない変数は変数の深さまで下げ、変数より深い定数は脱出として記録する。束縛は
//! `bind_var`と`bind_row`の2つだけなので、範囲の外から見える型はどれも、この走査を通って範囲の中の定数を受け取る。
//! `row_alias`の変数は束縛した形で作り、作ったときにはどの型からも届かない。走査は束縛の先を読むので、その深さは
//! 読まれない。
//! rowとラベルも同じ走査で束縛する。`add_labels`、`match_tails`、`extend_to_rigid`は`bind_row`を通る。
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
//!    変数を下げ定数を見つける仕事は、同じ深さの節点に降りなくても完全である。そこでは降りる代わりに、下の限った
//!    探索を走らせる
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
//!
//! 脱出の記録(`Table::scrubs`)は、`scrub`が組み直した複合の節点Nを鍵に、深さL₁の束ね手のための写し`to`と、外へ
//! 出た定数`tokens`を持つ。`tokens`は空でなく、どれもNの下にあるL₁より上の定数で、Nの下で`to`の下にないものの重み
//! はどれも`tokens`の重みの最大以下である。`to`は安定である。記録を作った束ねの後、`to`の下のどの変数も深さL₁以下で、
//! 深さlの変数はlに組み直した型にしか束縛されないので、L₁より上の定数は後で`to`の下に現れない。そこで重みが記録の
//! 重み以下の束ね手は、Nの代わりに`to`を歩き、記録の定数を脱出に足し、親にはその重みの最大を返す。親のcapはNの下を
//! すべて覆うので、Iは保たれる。取り除いた部分はもう歩かないので、そこにだけある束ね手と変数と浅い定数は見えないが、
//! 記録は脱出の後にだけあり、たどった束ねも脱出を記録するので、受け入れるプログラムは変わらない。写しにはcapを
//! 書かない。capを書くのは走査の`Leave`だけで、写しは次に届いた束ね手が1度歩く(docs/spec/types.mdの「範囲の外へ
//! 出る閉包」)。capと、深さで決める`scrub`と、記録を信じてよいのは閉路のない表でだけである。先送りした束ねが本当に
//! 閉路を閉じると、次の閉路のパスまでのcapは後ろの辺を数えず、`scrub`は定数を残しうる。その本体は必ずE2005を得る
//! ので、受け入れるプログラムは変わらない
//!
//! capがKでまだ印のない節点では、`search`が束ね手を探す。探索は印を付けた節点の局所のスタックで、各辺の前に予算
//! (`OCCURS_BUDGET`辺)を1つ使う。rowのtailの1歩も1辺である。capがK未満の節点と印のある節点には降りない。予算が
//! 尽きたら`unchecked`を立てて探索をやめ、走査はその節点がKを返したものとして続ける。capは書かない。束ねが
//! `unchecked`か、窓(`Table::window`)が空でなければ、`bind_var`と`bind_row`は束ねた変数を容疑者として窓に積む。
//! `cut_cycles`は窓の容疑者を根にして1回のTarjanを走らせ、2つ以上の節点を持つ強連結成分ごとに、その中の容疑者を
//! すべて`Error`に束ね直して1つのspanを返す。窓が空なら何もしない。本体の検査は、それを`start_solving`の最初、包含と
//! クラスの制約を解いた後、`finish_body`の最初で呼ぶ。
//!
//! パスはどの閉路も見つける。閉路は束ねでしかできず、閉路を閉じた最後の束ねは、`unchecked`だったか、窓が空でない
//! ときに作られたので窓にある。その束ねの変数は閉路の上にあり、結び目の容疑者はすべて切られる。パスの前の閉路は
//! 何も害さない。閉路のある本体は必ずE2005を得るので、受け入れられない。閉路の間に読んだcapと覚え書きは、切った
//! ときにすべて捨てる(docs/implementation/architecture.mdの「`eml_types` の内部」)。
//!
//! 探索は健全性のためでなく、診断のためにある。束ねで見つけた束ね手はそこで断られ、変数は未束縛のまま残り、後の
//! 使いは何も報告しない。先送りした束ねは次の決める所まで閉路の型を持ち、それと合わない後の使いは、それぞれ自分の
//! 不一致を報告する。予算は、後の場合を、前の束ねがすでに歩いた節点から`OCCURS_BUDGET`辺より下にある束ね手に限る。
//! 自分に届くrowのtailは、rowの歩きが束縛したtailをたどるので、いつも束ねで断る。

use std::ops::ControlFlow;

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

/// 束ねの歩きが、capが束ね手の重みに等しい節点の下で束ね手を探すときに見てよい辺の数(docs/spec/types.mdの「推論」)。
pub(super) const OCCURS_BUDGET: u32 = 32;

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

/// 脱出の記録の1項目。鍵の複合の節点Nを、重み`weight`(深さL₁)の束ね手のために`scrub`が組み直した写しが`to`
/// である。`tokens`は空でなく、どれもNの下にある深さL₁より上の範囲を持つ定数で、Nの下で`to`の下にないものの重みは
/// どれも`tokens`の重みの最大以下である(モジュールの注釈)。
#[derive(Debug, Clone)]
pub(super) struct Scrub {
    pub weight: u64,
    pub to: Ty,
    pub tokens: Vec<Token>,
}

/// `scrub`の1回の呼び出しの、代表ごとの結果。`ty`は組み直した型(変わらなければ代表自身)、`tokens`は下で外へ出る
/// 定数である。
struct Scrubbed {
    ty: Ty,
    tokens: Vec<Token>,
}

fn push_token(tokens: &mut Vec<Token>, token: Token) {
    if !tokens.contains(&token) {
        tokens.push(token);
    }
}

/// 深さ`level`の、保っていない未束縛の変数の重み。束縛する変数の重みでもある。
pub(super) fn var_weight(level: u32) -> u64 {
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

/// 束ね手の探索を止めた理由。
enum Stop {
    /// 予算を使い切った。
    Budget,
    /// 束ね手に出会った。
    Occurs,
}

/// 確かめた束縛。`unchecked`は、束ね手の探索が予算を使い切り、閉路がないことを確かめていないことである。
pub(super) struct Checked {
    pub binding: Binding,
    pub meet: Meet,
    pub unchecked: bool,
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
    /// 束ね手の探索がまだ見てよい辺の数。
    budget: u32,
    /// 探索が予算を使い切ったか。
    unchecked: bool,
}

impl<'t> LevelWalk<'t, '_, '_> {
    fn escape(&mut self, token: Token) {
        push_token(&mut self.escaped, token);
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

    /// capが束ね手の重みに等しい節点`root`の下で、束ね手を印つきの前順で探す。各辺の前に予算を1つ使い、使い
    /// 切ったら`unchecked`を立てて探索を終える。束ね手の束縛は先送りになり、閉路のパスが確かめる。
    fn search(&mut self, root: Ty) -> Result<(), UnifyError> {
        let table = self.table;
        let mut work = vec![root];
        while let Some(node) = work.pop() {
            let flow = table.shapes[node.0 as usize].try_for_each_child(|child| match child {
                Child::Ty(ty) => self.search_edge(ty, &mut work),
                Child::Row(row) => self.search_row(row, &mut work),
            });
            match flow {
                ControlFlow::Continue(()) => {}
                ControlFlow::Break(Stop::Budget) => {
                    self.unchecked = true;
                    return Ok(());
                }
                ControlFlow::Break(Stop::Occurs) => return Err(UnifyError::Occurs),
            }
        }
        Ok(())
    }

    fn spend(&mut self) -> ControlFlow<Stop> {
        if self.budget == 0 {
            return ControlFlow::Break(Stop::Budget);
        }
        self.budget -= 1;
        ControlFlow::Continue(())
    }

    /// 探索の型への辺。capがKより小さい節点と印のある節点の下には、束ね手がないか、探し終えている。
    fn search_edge(&mut self, ty: Ty, work: &mut Vec<Ty>) -> ControlFlow<Stop> {
        self.spend()?;
        let table = self.table;
        let ty = table.resolve(ty);
        match &table.shapes[ty.0 as usize] {
            TyShape::Var(var) => {
                if matches!(self.binder, Binding::Ty(binder, _) if *binder == *var) {
                    return ControlFlow::Break(Stop::Occurs);
                }
            }
            TyShape::Rigid(_) | TyShape::Error => {}
            TyShape::Con(..) | TyShape::Tuple(_) | TyShape::Fn { .. } => {
                // 使える記録を持つ節点のcapは記録の定数の重みより上なので、不変条件Iにより、capがKの節点の下にはない。
                // Iは閉路のない表でだけ成り立つので、窓が空のときだけ確かめる
                debug_assert!(
                    !table.window.is_empty()
                        || table
                            .scrubs
                            .get(&ty)
                            .is_none_or(|scrub| scrub.weight < self.weight),
                    "the search meets no usable escape record"
                );
                if self.caps[ty.0 as usize] >= self.weight && table.first_visit(ty) {
                    work.push(ty);
                }
            }
        }
        ControlFlow::Continue(())
    }

    /// 探索のrowの子。ラベルの型引数は型への辺で、末尾の1歩も辺である。束縛した末尾はたどる。
    fn search_row(&mut self, row: &'t Row, work: &mut Vec<Ty>) -> ControlFlow<Stop> {
        let mut row = row;
        loop {
            for label in &row.labels {
                for &arg in &label.args {
                    self.search_edge(arg, work)?;
                }
            }
            let Tail::Var(tail) = row.tail else {
                return ControlFlow::Continue(());
            };
            self.spend()?;
            match &self.table.row_vars[tail.0 as usize].binding {
                Some(bound) => row = bound,
                None if matches!(self.binder, Binding::Row(binder, _) if *binder == tail) => {
                    return ControlFlow::Break(Stop::Occurs);
                }
                None => return ControlFlow::Continue(()),
            }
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
                // 使える脱出の記録があれば、その定数を受け取って組み直した写しへ進む。元の節点には印もcapも書かない。
                // 親は記録の定数の重みの最大を受け取るので、元の節点の下で写しの下にないものも親のcapが覆う
                let (ty, floor) = table.follow(ty, self.weight, |token| self.escape(token));
                self.merge(floor);
                let cap = self.caps[ty.0 as usize];
                // 不変条件Iにより、下の重みはどれもK未満なので、束縛する変数も、下げる変数も、外へ出る定数もない
                if cap < self.weight {
                    return Ok(Visit::Weight(cap));
                }
                // この走査で訪ねた節点。`OPEN`は降りている途中の節点への後ろの辺で、閉路のある表でだけ起きる
                if !table.first_visit(ty) {
                    return Ok(Visit::Weight(if cap == OPEN { 0 } else { cap }));
                }
                // 点2により、下に残る仕事は束ね手を探すことだけなので、降りずに予算の中で探す。capは書かない
                if cap == self.weight {
                    self.search(ty)?;
                    return Ok(Visit::Weight(cap));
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
    pub(super) fn escape_checked(&mut self, binding: Binding) -> Result<Checked, UnifyError> {
        let (escaped, unchecked) = self.check_binding(&binding)?;
        if escaped.is_empty() {
            return Ok(Checked {
                binding,
                meet: Meet::Equal,
                unchecked,
            });
        }
        // 組み直しは歩きが成功した後で、束ねる前に走る。その間に失敗はないので、書いた記録は呼び出しが後で失敗しても
        // 正しいまま残る
        let weight = var_weight(self.binder_level(&binding));
        let scrubbed = match &binding {
            Binding::Ty(var, ty) => Binding::Ty(*var, self.scrub(*ty, weight)),
            Binding::Row(var, row) => Binding::Row(*var, self.scrub_row(row, weight)),
        };
        self.record_escapes(escaped, binding);
        Ok(Checked {
            binding: scrubbed,
            meet: Meet::Scrubbed,
            unchecked,
        })
    }

    /// 束縛を書く所で呼ぶ。閉路の確認が済んでいない束ねと、窓が空でない間の束ねを窓に積む。窓が空でない間は表が閉路を
    /// 持ちうるので、その間のcapと類は閉路の後ろの辺を数えておらず、それに頼る確認は閉路を見落としうる。
    pub(super) fn suspect(&mut self, var: Member, unchecked: bool) {
        if unchecked || !self.window.is_empty() {
            let span = self.kind_origin.origin().map(|origin| origin.span);
            self.window.push(Suspect { var, span });
        }
    }

    /// `ty`の中の、重み`weight`の束ね手から見て範囲の外へ出る定数を誤りの跡に置き換える。型の定数は`Error`にする。
    /// rowでは、定数を持つラベル(`var`のエフェクトか、型引数に定数を持つもの)を取り除き、そのrowの末尾を
    /// `Tail::Error`にする。末尾が定数のrowも同じである。取り除いたラベルの先で起きることは分からないので、範囲の外の
    /// 呼び出しはそれを足りないエフェクトとして報告しない。残したラベルは報告する。定数を持たない部分は同じ`Ty`の
    /// まま使う。組み直した節点は、脱出の記録(`Table::scrubs`)に元の節点を鍵にして書く。
    pub(super) fn scrub(&mut self, ty: Ty, weight: u64) -> Ty {
        let root = self.resolve(ty);
        let mut memo = FxHashMap::default();
        self.scrub_into(root, weight, &mut memo);
        memo[&root].ty
    }

    /// 束縛するrowを`scrub`と同じ規則で組み直す。ラベルの型引数は1つの覚え書きを共有する。
    fn scrub_row(&mut self, row: &Row, weight: u64) -> Row {
        let row = self.resolve_row(row);
        let mut memo = FxHashMap::default();
        for &arg in row.labels.iter().flat_map(|label| &label.args) {
            let arg = self.resolve(arg);
            self.scrub_into(arg, weight, &mut memo);
        }
        self.scrubbed_row(&row, weight, &memo)
    }

    /// `root`から下を組み直し、代表ごとの結果を`memo`に書く。覚え書きは呼び出しの間だけ持つ。下る前に「変わらない」を
    /// 置くので、閉路のある型でも終わる。
    fn scrub_into(&mut self, root: Ty, weight: u64, memo: &mut FxHashMap<Ty, Scrubbed>) {
        let mut walk = PostOrder::new(root);
        // 記録をたどった節点と、たどり着いた代表と、たどる間に受け取った定数
        let mut followed: FxHashMap<Ty, (Ty, Vec<Token>)> = FxHashMap::default();
        let mut children = Vec::new();
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(ty) => {
                    // 同じ呼び出しで組み直した節点は、記録をたどる前に覚え書きで引く。たどると、まだcapのない新しい
                    // 写しに着いて、それをまた歩くことになる
                    if memo.contains_key(&ty) {
                        continue;
                    }
                    memo.insert(
                        ty,
                        Scrubbed {
                            ty,
                            tokens: Vec::new(),
                        },
                    );
                    let mut tokens = Vec::new();
                    let (to, _) = self.follow(ty, weight, |token| push_token(&mut tokens, token));
                    if to != ty {
                        followed.insert(ty, (to, tokens));
                        walk.expand(ty, std::iter::once(to));
                        continue;
                    }
                    match &self.shapes[ty.0 as usize] {
                        TyShape::Rigid(rigid) => {
                            if constant_weight(self.rigids[rigid.0 as usize].level) > weight {
                                let token = Token::Rigid(*rigid);
                                memo.insert(
                                    ty,
                                    Scrubbed {
                                        ty: self.error,
                                        tokens: vec![token],
                                    },
                                );
                            }
                        }
                        TyShape::Var(_) | TyShape::Error => {}
                        shape => {
                            // capが束ね手の重み以下なら、不変条件Iにより下に外へ出る定数はない。`OPEN`と`UNKNOWN`はこの
                            // 比べで偽になり、まだ歩いていない写しと、`caps`が届かない新しい節点も降りる
                            let cap = self.caps.get(ty.0 as usize).copied().unwrap_or(UNKNOWN);
                            if cap <= weight {
                                continue;
                            }
                            // ラベルが定数を持つかは型引数の結果で分かるので、型引数も子にする
                            shape.for_each_child(|child| match child {
                                Child::Ty(child) => children.push(self.resolve(child)),
                                Child::Row(row) => children.extend(
                                    self.resolved_labels(row)
                                        .flat_map(|label| &label.args)
                                        .map(|&arg| self.resolve(arg)),
                                ),
                            });
                            walk.expand(ty, children.drain(..));
                        }
                    }
                }
                Step::Leave(ty) => {
                    let scrubbed = match followed.remove(&ty) {
                        Some((to, mut tokens)) => {
                            let target = &memo[&to];
                            for &token in &target.tokens {
                                push_token(&mut tokens, token);
                            }
                            Scrubbed {
                                ty: target.ty,
                                tokens,
                            }
                        }
                        None => self.scrubbed_node(ty, weight, memo),
                    };
                    memo.insert(ty, scrubbed);
                }
            }
        }
    }

    /// 子を組み直し終えた複合の節点`ty`の結果。子とrowが定数を持てば組み直した節点を割り当て、記録に書く。定数は、
    /// 束ねの歩きが出会う順(子の順、rowではラベルごとにエフェクト、型引数、最後に末尾)に並べる。
    fn scrubbed_node(&mut self, ty: Ty, weight: u64, memo: &FxHashMap<Ty, Scrubbed>) -> Scrubbed {
        let carried = |table: &Self, child: Ty| &memo[&table.resolve(child)];
        let mut tokens = Vec::new();
        self.shapes[ty.0 as usize].for_each_child(|child| match child {
            Child::Ty(child) => {
                for &token in &carried(self, child).tokens {
                    push_token(&mut tokens, token);
                }
            }
            Child::Row(row) => {
                for label in self.resolved_labels(row) {
                    if self.effect_escapes(label.effect, weight) {
                        push_token(&mut tokens, Token::Effect(label.effect));
                    }
                    for &arg in &label.args {
                        for &token in &carried(self, arg).tokens {
                            push_token(&mut tokens, token);
                        }
                    }
                }
                if let Tail::Var(var) = self.resolved_tail(row)
                    && self.row_escapes(var, weight)
                {
                    push_token(&mut tokens, Token::Row(var));
                }
            }
        });
        if tokens.is_empty() {
            return Scrubbed { ty, tokens };
        }
        let replaced = |table: &Self, child: Ty| carried(table, child).ty;
        let shape = match &self.shapes[ty.0 as usize] {
            TyShape::Con(def, args, rows) => TyShape::Con(
                *def,
                args.iter().map(|&arg| replaced(self, arg)).collect(),
                rows.iter()
                    .map(|row| self.scrubbed_row(row, weight, memo))
                    .collect(),
            ),
            TyShape::Tuple(elements) => TyShape::Tuple(
                elements
                    .iter()
                    .map(|&element| replaced(self, element))
                    .collect(),
            ),
            TyShape::Fn {
                param,
                lin,
                row,
                ret,
            } => TyShape::Fn {
                param: replaced(self, *param),
                lin: *lin,
                row: self.scrubbed_row(row, weight, memo),
                ret: replaced(self, *ret),
            },
            TyShape::Var(_) | TyShape::Error | TyShape::Rigid(_) => {
                unreachable!("only a compound node is rebuilt")
            }
        };
        let to = self.alloc(shape);
        // 記録をたどれる束ね手は、この節点に着く前にたどっている。残っている記録は、より低い重みのものである
        debug_assert!(
            self.scrubs
                .get(&ty)
                .is_none_or(|scrub| scrub.weight < weight),
            "a usable record is followed before its node is rebuilt"
        );
        self.scrubs.insert(
            ty,
            Scrub {
                weight,
                to,
                tokens: tokens.clone(),
            },
        );
        Scrubbed { ty: to, tokens }
    }

    /// 定数を持つラベルを取り除いたrow。残したラベルの型引数は替えない。
    fn scrubbed_row(&self, row: &Row, weight: u64, memo: &FxHashMap<Ty, Scrubbed>) -> Row {
        let row = self.resolve_row(row);
        let carries = |label: &Label| {
            self.effect_escapes(label.effect, weight)
                || label
                    .args
                    .iter()
                    .any(|&arg| !memo[&self.resolve(arg)].tokens.is_empty())
        };
        let (dropped, labels): (Vec<Label>, Vec<Label>) =
            row.labels.into_iter().partition(|label| carries(label));
        let tail = match row.tail {
            Tail::Var(var) if self.row_escapes(var, weight) => Tail::Error,
            _ if !dropped.is_empty() => Tail::Error,
            tail => tail,
        };
        Row { labels, tail }
    }

    /// `effect`が、重み`weight`の束ね手から見て外へ出る`var`の地点のエフェクトか。
    fn effect_escapes(&self, effect: EffectId, weight: u64) -> bool {
        matches!(
            self.effect_levels.borrow().get(&effect),
            Some(EffectLevel::Scoped(level)) if constant_weight(*level) > weight
        )
    }

    /// 未束縛のrow変数`var`が、重み`weight`の束ね手から見て外へ出るrigidなrow変数か。
    fn row_escapes(&self, var: RowVar, weight: u64) -> bool {
        let info = &self.row_vars[var.0 as usize];
        info.rigid.is_some() && constant_weight(info.level.get()) > weight
    }

    /// 範囲を持つ定数の重み。
    fn token_weight(&self, token: Token) -> u64 {
        match token {
            Token::Rigid(rigid) => constant_weight(self.rigids[rigid.0 as usize].level),
            Token::Row(var) => constant_weight(self.row_vars[var.0 as usize].level.get()),
            Token::Effect(effect) => match self.effect_levels.borrow().get(&effect) {
                Some(EffectLevel::Scoped(level)) => constant_weight(*level),
                // 外へ出るエフェクトは`effect_escapes`が`Scoped`のものだけを選ぶ。0にすると親のcapが記録の定数を
                // 数えなくなり、後の深い束ね手が脱出を見落とすので、黙って続けない
                _ => unreachable!("an escaping effect has a scoped level"),
            },
        }
    }

    /// 重み`weight`の束ね手が使える記録があるかぎり、`ty`から記録をたどる。記録の定数を`token`に渡し、たどり着いた
    /// 代表と、渡した定数の重みの最大を返す。記録は自分の重み以下の束ね手にだけ使える。より重い束ね手は、記録が
    /// 消した浅い定数を持ちうるからである。最大は記録の定数から求め、たどった節点のcapは使わない。capは、途中で
    /// 止まった歩きの後には`OPEN`でありうる。
    fn follow(&self, ty: Ty, weight: u64, mut token: impl FnMut(Token)) -> (Ty, u64) {
        let mut ty = ty;
        let mut floor = 0;
        while let Some(scrub) = self.scrubs.get(&ty).filter(|scrub| scrub.weight >= weight) {
            // 写しは鍵の節点より後に割り当てるので、たどりは終わる
            debug_assert!(scrub.to.0 > ty.0, "a record points at a later copy");
            for &escaped in &scrub.tokens {
                floor = floor.max(self.token_weight(escaped));
                token(escaped);
            }
            ty = self.resolve(scrub.to);
        }
        (ty, floor)
    }

    /// `binding`の束縛を確かめる。束縛する変数が型かrowの中に現れれば`Occurs`を返す。そうでなければ、変数より深い
    /// 変数を下げ、変数より深い定数と、束ね手の探索が予算を使い切ったかを返す。
    fn check_binding(&mut self, binding: &Binding) -> Result<(Vec<Token>, bool), UnifyError> {
        let level = self.binder_level(binding);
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
                budget: OCCURS_BUDGET,
                unchecked: false,
            };
            walk.run().map(|()| (walk.escaped, walk.unchecked))
        };
        self.caps = caps;
        result
    }

    /// 束縛する変数の深さ。
    fn binder_level(&self, binding: &Binding) -> u32 {
        match *binding {
            Binding::Ty(var, _) => self.ty_vars[var.0 as usize].level.get(),
            Binding::Row(var, _) => self.row_vars[var.0 as usize].level.get(),
        }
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
        any_preorder(Child::Ty(ty), |node, work| {
            self.reach_step(binding, node, work)
        })
    }

    /// `binding`の変数を、いくつかの型で順に探す歩きを始める。印は型をまたいで保つ。前の型で探し終えた節点の下には
    /// 変数がないので、もう一度歩かなくてよい。通る辺の数は`ESCAPE_NAME_BUDGET`までである。脱出の診断が名指す束縛を
    /// 探すために使う(docs/implementation/diagnostics.mdの「表示」)。
    pub fn reaches_any<'r>(&'r self, binding: &'r Binding) -> Reach<'r> {
        Reach {
            table: self,
            binding,
            left: ESCAPE_NAME_BUDGET,
            _marks: self.start_walk(),
        }
    }

    /// 束縛を探す歩きの1歩。`binding`の変数なら真を返し、そうでなければ、まだ訪れていない節点の子と束縛を積む。
    fn reach_step<'a>(
        &'a self,
        binding: &Binding,
        node: Child<'a>,
        work: &mut Vec<Child<'a>>,
    ) -> bool {
        match node {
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
        }
    }
}

/// 脱出の診断が範囲の外の束縛を名指すために歩く、辺の数の上限。予算を使い切った診断は束縛を名指さない
/// (docs/implementation/diagnostics.mdの「表示」)。
pub(crate) const ESCAPE_NAME_BUDGET: usize = 4096;

/// [`Table::reaches_any`]の歩き。持つ間は表の印を使う。
pub(crate) struct Reach<'r> {
    table: &'r Table<'r>,
    binding: &'r Binding,
    /// まだ通れる辺の数。
    left: usize,
    _marks: Walk<'r>,
}

impl Reach<'_> {
    /// `ty`の中に`binding`の変数があるか。予算を使い切ったら`None`を返し、その後の呼び出しも`None`を返す。
    pub fn reaches(&mut self, ty: Ty) -> Option<bool> {
        let (table, binding) = (self.table, self.binding);
        let left = &mut self.left;
        let mut spent = false;
        let found = any_preorder(Child::Ty(ty), |node, work| {
            if *left == 0 {
                spent = true;
                return true;
            }
            *left -= 1;
            table.reach_step(binding, node, work)
        });
        (!spent).then_some(found)
    }
}

/// 窓に積む束ねた変数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Member {
    Ty(TyVar),
    Row(RowVar),
}

/// 閉路の確認が済んでいない束ね。`span`は束ねたときの表の由来の位置である。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Suspect {
    pub var: Member,
    pub span: Option<Span>,
}

/// 閉路のパスのグラフの節点。`Ty`の節点は`Ty`の番号、束縛したrowの変数は型の節点の後の番号を持つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Node {
    Ty(Ty),
    Row(RowVar),
}

/// 節点の次の辺の位置。複合の節点では`child`が子の番号で、rowの子の中では`label`と`arg`がラベルの型引数を、
/// `tail`が末尾をもう見たかを指す。型変数の節点と束縛したrowの変数は、`child`を0のまま使う。
#[derive(Debug, Clone, Copy, Default)]
struct Cursor {
    child: usize,
    label: usize,
    arg: usize,
    tail: bool,
}

impl Cursor {
    /// rowの次の辺。ラベルの型引数を順に返し、最後に束縛した末尾の変数を返す。
    fn row_edge(&mut self, table: &Table<'_>, row: &Row) -> Option<Node> {
        while let Some(label) = row.labels.get(self.label) {
            if let Some(&arg) = label.args.get(self.arg) {
                self.arg += 1;
                return Some(Node::Ty(arg));
            }
            self.label += 1;
            self.arg = 0;
        }
        if std::mem::replace(&mut self.tail, true) {
            return None;
        }
        match row.tail {
            Tail::Var(var) if table.row_vars[var.0 as usize].binding.is_some() => {
                Some(Node::Row(var))
            }
            Tail::Var(_) | Tail::Closed | Tail::Error => None,
        }
    }
}

/// Tarjanの算法の、まだ訪ねていない節点の番号。
const UNVISITED: u32 = u32::MAX;

/// 閉路のパスのTarjanの算法の状態。配列は節点の番号で引き、`seat`は窓での位置(窓にない節点は`u32::MAX`)である。
struct Tarjan {
    types: usize,
    index: Vec<u32>,
    low: Vec<u32>,
    on_path: Vec<bool>,
    seat: Vec<u32>,
    counter: u32,
    path: Vec<Node>,
    frames: Vec<(Node, Cursor)>,
}

impl Tarjan {
    fn new(types: usize, rows: usize) -> Tarjan {
        let size = types + rows;
        Tarjan {
            types,
            index: vec![UNVISITED; size],
            low: vec![0; size],
            on_path: vec![false; size],
            seat: vec![u32::MAX; size],
            counter: 0,
            path: Vec::new(),
            frames: Vec::new(),
        }
    }

    fn slot(&self, node: Node) -> usize {
        match node {
            Node::Ty(ty) => ty.0 as usize,
            Node::Row(var) => self.types + var.0 as usize,
        }
    }

    fn enter(&mut self, node: Node) {
        let slot = self.slot(node);
        self.index[slot] = self.counter;
        self.low[slot] = self.counter;
        self.counter += 1;
        self.on_path[slot] = true;
        self.path.push(node);
        self.frames.push((node, Cursor::default()));
    }

    /// 辺を見終えた一番上の節点を降ろす。それが成分の根なら成分を道から外し、2つ以上の節点を持てば返す。
    fn leave(&mut self, node: Node) -> Option<Vec<Node>> {
        self.frames.pop();
        let slot = self.slot(node);
        if let Some(&(parent, _)) = self.frames.last() {
            let parent = self.slot(parent);
            self.low[parent] = self.low[parent].min(self.low[slot]);
        }
        if self.low[slot] != self.index[slot] {
            return None;
        }
        let start = self
            .path
            .iter()
            .rposition(|&member| member == node)
            .expect("the root of a component is on the path");
        let component = self.path.split_off(start);
        for &member in &component {
            let slot = self.slot(member);
            self.on_path[slot] = false;
        }
        (component.len() >= 2).then_some(component)
    }
}

impl Table<'_> {
    /// 閉路のパス。窓のメンバーから1回のTarjanの算法で強連結成分を求め、2つ以上の節点を持つ成分(結び目)ごとに、
    /// その中の窓のメンバーをすべて切る。型の変数は`Error`に、rowの変数は`<| Error>`に束ね直す。結び目ごとに、
    /// 閉路を閉じた束ねのspanを返す(`closing_seat`)。窓が空ならすぐに終わる。
    ///
    /// どの閉路も見つかる。閉路を閉じた最後の束ねは、探索が予算を使い切ったか窓が空でなかったので、窓にあるから
    /// である。閉路は窓のメンバーの束縛を通るので、結び目の窓のメンバーをすべて切ると、結び目の中の閉路は残らない。
    /// 何かを切ったら、切った束縛を通して求めたものでありうる覚え書きをすべて捨てる(`forget_memos`)。窓は、切ったか
    /// どうかによらず空にする。
    pub(crate) fn cut_cycles(&mut self) -> Vec<Option<Span>> {
        if self.window.is_empty() {
            return Vec::new();
        }
        let window = std::mem::take(&mut self.window);
        let mut walk = Tarjan::new(self.shapes.len(), self.row_vars.len());
        let member_node = |var: Member| match var {
            Member::Ty(var) => Node::Ty(self.ty_vars[var.0 as usize].node),
            Member::Row(var) => Node::Row(var),
        };
        for (position, suspect) in window.iter().enumerate() {
            let slot = walk.slot(member_node(suspect.var));
            walk.seat[slot] = position as u32;
        }
        // 切るメンバーと、結び目ごとの閉路を閉じた束ねの窓での位置。束縛は歩きの後で書き換える
        let mut cuts: Vec<Node> = Vec::new();
        let mut knots: Vec<u32> = Vec::new();
        for suspect in &window {
            let root = member_node(suspect.var);
            if walk.index[walk.slot(root)] != UNVISITED {
                continue;
            }
            walk.enter(root);
            while let Some((node, cursor)) = walk.frames.last_mut() {
                let node = *node;
                if let Some(next) = self.next_edge(node, cursor) {
                    let (from, to) = (walk.slot(node), walk.slot(next));
                    if walk.index[to] == UNVISITED {
                        walk.enter(next);
                    } else if walk.on_path[to] {
                        walk.low[from] = walk.low[from].min(walk.index[to]);
                    }
                    continue;
                }
                let Some(component) = walk.leave(node) else {
                    continue;
                };
                let members: Vec<Node> = component
                    .iter()
                    .copied()
                    .filter(|&member| walk.seat[walk.slot(member)] != u32::MAX)
                    .collect();
                if !members.is_empty() {
                    knots.push(self.closing_seat(&component, |node| walk.seat[walk.slot(node)]));
                    cuts.extend(members);
                } else {
                    // 閉路の最後の束ねは窓にあるので起きない。起きれば、結び目の束縛した変数をすべて切る
                    debug_assert!(false, "a knot without a member of the window");
                    knots.push(u32::MAX);
                    cuts.extend(component.iter().copied().filter(|&member| match member {
                        Node::Ty(ty) => matches!(
                            self.shapes[ty.0 as usize],
                            TyShape::Var(var) if self.ty_vars[var.0 as usize].binding.is_some()
                        ),
                        Node::Row(_) => true,
                    }));
                }
            }
        }
        if cuts.is_empty() {
            return Vec::new();
        }
        for node in cuts {
            match node {
                Node::Ty(ty) => {
                    let TyShape::Var(var) = self.shapes[ty.0 as usize] else {
                        unreachable!("a member of a knot that is a type is a variable")
                    };
                    self.ty_vars[var.0 as usize].binding = Some(self.error);
                }
                Node::Row(var) => self.row_vars[var.0 as usize].binding = Some(Row::error()),
            }
        }
        self.forget_memos();
        knots
            .into_iter()
            .map(|last| window.get(last as usize).and_then(|suspect| suspect.span))
            .collect()
    }

    /// 結び目`component`の閉路を閉じた束ねの、窓での位置。窓での位置がt以下のメンバーの束縛と、窓が開く前の束縛
    /// だけで結び目が閉路を持つ、最も小さいtである。結び目の中で最初に閉路を閉じた束ねで、後で結び目に入った束ね
    /// ではない。閉路が1つの結び目なら、予算の中ではこの束ねが断られるので、報告は予算の両側で同じ式を指す
    /// (docs/spec/types.mdの「推論」)。tは位置の二分探索で求め、各回で結び目の中だけを深さ優先にたどる。結び目の
    /// 節点の数をk、そこから出る辺の数をeとして、手間はO((k + e) log k)である。
    /// 結び目は切ったときにしかできず、それはE2005を得る本体だけである。`seat`は窓のメンバーでない節点に`u32::MAX`を
    /// 返す。
    fn closing_seat(&self, component: &[Node], seat: impl Fn(Node) -> u32) -> u32 {
        let mut seats: Vec<u32> = component
            .iter()
            .map(|&node| seat(node))
            .filter(|&seat| seat != u32::MAX)
            .collect();
        seats.sort_unstable();
        // メンバーが1つなら、その束ねが閉路を閉じた。よくある場合で、結び目の索引を作らずに済ませる
        if let [only] = seats[..] {
            return only;
        }
        let local: FxHashMap<Node, usize> = component
            .iter()
            .enumerate()
            .map(|(index, &node)| (node, index))
            .collect();
        // 位置がt以下の束縛だけで、結び目の中に閉路があるか。色は0が未訪問、1が道の上、2が済み
        let cyclic = |t: u32| {
            let mut color = vec![0u8; component.len()];
            let mut frames: Vec<(Node, Cursor)> = Vec::new();
            for (start, &root) in component.iter().enumerate() {
                if color[start] != 0 {
                    continue;
                }
                color[start] = 1;
                frames.push((root, Cursor::default()));
                while let Some((node, cursor)) = frames.last_mut() {
                    let node = *node;
                    let next = if seat(node) > t && seat(node) != u32::MAX {
                        None
                    } else {
                        self.next_edge(node, cursor)
                    };
                    match next {
                        Some(next) => match local.get(&next) {
                            Some(&index) if color[index] == 1 => return true,
                            Some(&index) if color[index] == 0 => {
                                color[index] = 1;
                                frames.push((next, Cursor::default()));
                            }
                            _ => {}
                        },
                        None => {
                            color[local[&node]] = 2;
                            frames.pop();
                        }
                    }
                }
            }
            false
        };
        // 最も後の位置では、結び目全体が強連結なので閉路がある
        let (mut low, mut high) = (0, seats.len() - 1);
        while low < high {
            let middle = (low + high) / 2;
            if cyclic(seats[middle]) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        seats[low]
    }

    /// 最後のモードの書き出しが、前に読んでから閉路に出会ったか(`Exporter`)。読むと印を消すので、同じ閉路を2度
    /// 報告しない。
    pub(crate) fn take_cycle_seen(&self) -> bool {
        self.cycle_seen.replace(false)
    }

    /// 節点`node`の`cursor`の次の辺。生の束縛を読み、`skip`は使わない。
    fn next_edge(&self, node: Node, cursor: &mut Cursor) -> Option<Node> {
        match node {
            Node::Row(var) => {
                let row = self.row_vars[var.0 as usize]
                    .binding
                    .as_ref()
                    .expect("a row node is a bound row variable");
                cursor.row_edge(self, row)
            }
            Node::Ty(ty) => {
                let shape = &self.shapes[ty.0 as usize];
                if let TyShape::Var(var) = shape {
                    if std::mem::replace(&mut cursor.tail, true) {
                        return None;
                    }
                    return self.ty_vars[var.0 as usize].binding.map(Node::Ty);
                }
                loop {
                    match shape.child(cursor.child)? {
                        Child::Ty(child) => {
                            cursor.child += 1;
                            return Some(Node::Ty(child));
                        }
                        Child::Row(row) => {
                            if let Some(next) = cursor.row_edge(self, row) {
                                return Some(next);
                            }
                            *cursor = Cursor {
                                child: cursor.child + 1,
                                ..Cursor::default()
                            };
                        }
                    }
                }
            }
        }
    }

    /// 切った後に、束縛を通して求めた覚え書きをすべて捨てる(docs/implementation/architecture.mdの
    /// 「`eml_types` の内部」の覚え書きの表)。覚え書きを足すときは、ここに1行を足す。`kind_memo`は捨てない。最後の
    /// 閉路のパスより前には変数のない宣言の型の項目しかなく、切っても変わらないからである。
    fn forget_memos(&mut self) {
        self.caps.fill(UNKNOWN);
        for info in &self.ty_vars {
            info.skip.set(None);
        }
        for info in &self.row_vars {
            info.skip.set(None);
        }
        self.classes.reset();
        self.settled.clear();
        self.clashes.clear();
        self.scrubs.clear();
        self.binds += 1;
        self.cuts += 1;
    }
}
