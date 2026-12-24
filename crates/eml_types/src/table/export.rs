use rustc_hash::FxHashMap;

use eml_hir::ParamSort;

use super::*;
use crate::kind::summary::BodyKinds;
use crate::store::{ERROR_TEXT, TYPE_TEXT_LIMIT, TypeNames};
use crate::walk::{PostOrder, Step};

/// 推論の表の型を型の表に書き出す。後の段階と診断の文言に渡す形で、解けていない型変数と row 変数は `_` として残す。
///
/// 使い方は2つある (docs/implementation/architecture.md の「`eml_types` の内部」)。
/// Kind を解く前の診断のための書き出し (`diagnostic`) は、決まっていない矢印を `Poly` に、決まらなかった型変数を
/// `Flexible(Poly)` にする。診断の表示は線形性を書かないので、文字列は変わらない。SCC を解いた後の書き出し (`solved`) は、
/// Kind変数の値を`BodyKinds`から引く。
///
/// 推論の表は部分を共有するので、書き出した結果を`Ty`ごとに覚え、表の各節点を1回だけ書き出す。覚えるのは渡された
/// `Ty`とその代表の両方である。表を借りている間は表を変更できないので、覚えた結果が古くなることはない
/// (docs/implementation/architecture.mdの「`eml_types`の内部」)。記録を表の大きさの配列にしないのは、診断のために
/// 短命の`Exporter`を何度も作っても、費用が書き出した節点の数に比例するようにするためである。表を借り直すたびに
/// 書き出し直すと節点の数と回数の積の時間がかかる持ち主は、記録を[`ExportMemo`]で引き継ぐ。
pub(crate) struct Exporter<'t, 'c, 's, 'k> {
    table: &'t Table<'c>,
    types: &'s mut TypeStore,
    done: FxHashMap<Ty, TypeId>,
    /// `None` は診断のための書き出しである。
    kinds: Option<BodyKinds<'k>>,
    /// `:type` の問い合わせの型を書くときだけ持つ。
    names: Option<&'k VarNames>,
    /// 領域の定数を`Unit`に消すか。本体の型の書き出しだけが消す。領域の定数は値を持たず、instanceの頭にも書けない
    /// ので、消してもコードもinstanceの選び方も変わらない (docs/spec/types.mdの「`run_heap`の適用」)。
    erase_regions: bool,
    /// [`ExportMemo`]を引き継ぐ書き出しが持つ、記録を作ったときの束ねの数。ほかの書き出しは`None`である。
    stamp: Option<u64>,
    /// 表示のための書き出し(`for_text`)が、あと何文字の分の節点に入れるか。ほかの書き出しは`None`である。
    left: Option<usize>,
    /// 表示のための書き出しが、型構成子の名前の長さを引く表。表示に使うものと同じである。
    text_names: Option<&'k dyn TypeNames>,
}

/// 診断のための書き出しの記録を、表を借り直した後の書き出しへ引き継ぐ (docs/implementation/architecture.mdの
/// 「`eml_types` の内部」)。型を束ねると書き出しの結果が変わるので、記録は束ねの数が変わっていないときだけ使う。
/// 束ねの数は表ごとに数え、記録の型のIDは型の表のものなので、1つの記録は1つの表と1つの型の表にだけ使う。
#[derive(Default)]
pub(crate) struct ExportMemo {
    binds: u64,
    done: FxHashMap<Ty, TypeId>,
}

/// `:type` の問い合わせの型を書くときの変数の名前 (docs/spec/types.md の「REPL の入力」)。型変数は代表の `Ty` で引く。
/// 名前のない row 変数は、閉じた row として書く。
#[derive(Debug, Default)]
pub(crate) struct VarNames {
    pub types: FxHashMap<Ty, String>,
    pub rows: FxHashMap<RowVar, String>,
}

impl<'t, 'c, 's, 'k> Exporter<'t, 'c, 's, 'k> {
    pub fn diagnostic(table: &'t Table<'c>, types: &'s mut TypeStore) -> Exporter<'t, 'c, 's, 'k> {
        Exporter {
            table,
            types,
            done: FxHashMap::default(),
            kinds: None,
            names: None,
            erase_regions: false,
            stamp: None,
            left: None,
            text_names: None,
        }
    }

    /// 表示するためだけの診断の書き出し。表示は型のテキストを`TYPE_TEXT_LIMIT`文字で切るので、深い型でも、
    /// 前順で`TYPE_TEXT_LIMIT`文字の分の節点に入った後は、下を訪ねずに誤りの型を返す。入るどの節点も、表示がその
    /// 最初の子より前に書く文字数の下限を使う。型構成子は名前の長さと、引数があれば区切りの1文字、括弧の要る位置の
    /// 矢印は`(`の1文字、タプルと葉は1文字で、どれも`{error}`の7文字までである。閉路の後ろの辺は`{error}`と書く
    /// からである。覚え書きに当たった節点も使う。素の位置(根、タプルの要素、矢印の戻り)の矢印は何も書かずに引数
    /// から始めるので使わないが、引数はいつも1文字以上を使う。そのため、節点に入るのはその前に使った文字数が上限
    /// より少ない間だけで、表示の最初の`TYPE_TEXT_LIMIT - 1`文字は予算の中の節点から来る。予算の外の節点が書くのは、
    /// 上限より後の文字だけである。名前の長さは、表示に使う`names`で引く。子は表示の順に訪ね、残りの予算より多くは
    /// 積まない。入る節点の数は予算の2倍で抑えられる。
    /// テキストを比べるほかは、結果を型として使わない(docs/implementation/architecture.mdの「`eml_types`の内部」)。
    pub fn for_text(
        table: &'t Table<'c>,
        types: &'s mut TypeStore,
        names: &'k dyn TypeNames,
    ) -> Exporter<'t, 'c, 's, 'k> {
        let mut exporter = Exporter::diagnostic(table, types);
        exporter.left = Some(TYPE_TEXT_LIMIT);
        exporter.text_names = Some(names);
        exporter
    }

    /// `memo`の記録を引き継ぐ診断のための書き出し。前に書き出してから束ねがあれば、記録を捨てる。持ち主は本体の
    /// 推論の最後の閉路のパスの後に走る。
    pub fn diagnostic_with(
        table: &'t Table<'c>,
        types: &'s mut TypeStore,
        mut memo: ExportMemo,
    ) -> Exporter<'t, 'c, 's, 'k> {
        if memo.binds != table.binds {
            memo.done.clear();
        }
        let mut exporter = Exporter::diagnostic(table, types);
        exporter.done = memo.done;
        exporter.stamp = Some(table.binds);
        exporter
    }

    /// [`Exporter::diagnostic_with`]で作った書き出しの記録を返す。
    pub fn into_memo(self) -> ExportMemo {
        ExportMemo {
            binds: self.stamp.expect("the exporter took a memo"),
            done: self.done,
        }
    }

    pub fn solved(
        table: &'t Table<'c>,
        types: &'s mut TypeStore,
        kinds: BodyKinds<'k>,
    ) -> Exporter<'t, 'c, 's, 'k> {
        Exporter {
            table,
            types,
            done: FxHashMap::default(),
            kinds: Some(kinds),
            names: None,
            erase_regions: true,
            stamp: None,
            left: None,
            text_names: None,
        }
    }

    /// 名前を付けた変数を `Rigid` に、名前のない row 変数を閉じた row にして書き出す。`:type` の型の文字列を、型の
    /// 表示の処理 (`TypeStore::display`) で作るためである。
    pub fn named(
        table: &'t Table<'c>,
        types: &'s mut TypeStore,
        names: &'k VarNames,
    ) -> Exporter<'t, 'c, 's, 'k> {
        Exporter {
            table,
            types,
            done: FxHashMap::default(),
            kinds: None,
            names: Some(names),
            erase_regions: false,
            stamp: None,
            left: None,
            text_names: None,
        }
    }

    /// 書き出した本体の型の `joins`。診断のための書き出しでは空である。
    pub fn into_joins(self) -> Vec<Vec<u32>> {
        self.kinds.map_or_else(Vec::new, BodyKinds::into_joins)
    }

    fn kind(&mut self, var: KindVar) -> Lin {
        match &mut self.kinds {
            Some(kinds) => kinds.lin(var),
            None => Lin::Poly,
        }
    }

    pub fn export(&mut self, root: Ty) -> TypeId {
        self.export_at(root, true)
    }

    /// `root`を書き出す。`bare`は、表示で`root`を括弧で包まない素の位置に書くかで、表示のための書き出しの予算だけが
    /// 読む。
    fn export_at(&mut self, root: Ty, bare: bool) -> TypeId {
        if let Some(&id) = self.done.get(&root) {
            return id;
        }
        let table = self.table;
        let mut walk = PostOrder::new((root, bare));
        let mut pending: Vec<Pending> = Vec::new();
        let mut children = Vec::new();
        while let Some(step) = walk.next() {
            match step {
                Step::Enter((ty, bare)) => {
                    // 予算の外の節点は訪ねない。親は前に書き出した値か誤りの型を読む(`exported`)
                    if !self.spend(ty, bare) {
                        continue;
                    }
                    if let Some(&id) = self.done.get(&ty) {
                        self.on_cycle(ty, id);
                        continue;
                    }
                    let rep = table.resolve(ty);
                    if let Some(&id) = self.done.get(&rep) {
                        // 閉路の後ろの辺では`ty`を記録しない。開いた節点の値は、その`Leave`で替わる
                        if !self.on_cycle(rep, id) {
                            self.done.insert(ty, id);
                        }
                        continue;
                    }
                    let shape = &table.shapes[rep.0 as usize];
                    let (lin, rows) = match shape {
                        TyShape::Con(_, _, rows) => (
                            None,
                            rows.iter().map(|row| table.resolve_row(row)).collect(),
                        ),
                        TyShape::Tuple(_) => (None, Vec::new()),
                        // `joins`は最初に現れた順に番号を付けるので、子より先にKindを引く
                        TyShape::Fn { lin, row, .. } => {
                            (Some(self.arrow_lin(*lin)), vec![table.resolve_row(row)])
                        }
                        TyShape::Var(_) | TyShape::Rigid(_) | TyShape::Error => {
                            let id = self.leaf(rep);
                            self.done.insert(rep, id);
                            if ty != rep {
                                self.done.insert(ty, id);
                            }
                            continue;
                        }
                    };
                    // 予算の外の子は積まない。積んだどの子も、次の子より前に予算を1つ以上使う
                    let limit = self.left.unwrap_or(usize::MAX);
                    match shape {
                        // 表示は、型引数とrowの型引数を宣言の順に混ぜて書く。表示のための書き出しは同じ順に訪ねる。
                        // ほかの書き出しは型引数を先に訪ね、`TypeId`を作る順を変えない
                        TyShape::Con(id, args, _) if self.left.is_some() => {
                            let (mut args, mut row_args) = (args.iter(), rows.iter());
                            for sort in &table.data_kinds()[*id].sorts {
                                let room = limit - children.len().min(limit);
                                match sort {
                                    ParamSort::Type => children.extend(
                                        args.next().filter(|_| room > 0).map(|&arg| (arg, false)),
                                    ),
                                    ParamSort::Row => {
                                        if let Some(row) = row_args.next() {
                                            children.extend(label_args(row).take(room));
                                        }
                                    }
                                }
                            }
                        }
                        TyShape::Con(_, args, _) => {
                            children.extend(args.iter().map(|&arg| (arg, false)));
                            children.extend(rows.iter().flat_map(label_args));
                        }
                        TyShape::Tuple(elements) => children
                            .extend(elements.iter().map(|&element| (element, true)).take(limit)),
                        TyShape::Fn { param, ret, .. } => {
                            children.push((*param, false));
                            children.extend(label_args(&rows[0]));
                            children.push((*ret, true));
                            children.truncate(limit);
                        }
                        TyShape::Var(_) | TyShape::Rigid(_) | TyShape::Error => {
                            unreachable!("a leaf is exported on entry")
                        }
                    }
                    // 開いた節点の値。新しい型を作らない
                    self.done.insert(rep, self.types.error());
                    pending.push(Pending { lin, rows });
                    walk.expand((ty, bare), children.drain(..));
                }
                Step::Leave((ty, _)) => {
                    let rep = table.resolve(ty);
                    let Pending { lin, rows } = pending.pop().expect("an entered node is pending");
                    let kind = match &table.shapes[rep.0 as usize] {
                        TyShape::Con(id, args, _) => TypeKind::Con {
                            id: *id,
                            args: args.iter().map(|&arg| self.exported(arg)).collect(),
                            rows: rows.iter().map(|row| self.row_type(row)).collect(),
                        },
                        TyShape::Tuple(elements) => TypeKind::Tuple(
                            elements
                                .iter()
                                .map(|&element| self.exported(element))
                                .collect(),
                        ),
                        TyShape::Fn { param, ret, .. } => {
                            let RowType { effects, tail } = self.row_type(&rows[0]);
                            TypeKind::Fn {
                                param: self.exported(*param),
                                lin: lin.expect("an arrow has its linearity"),
                                effects,
                                tail,
                                ret: self.exported(*ret),
                            }
                        }
                        TyShape::Var(_) | TyShape::Rigid(_) | TyShape::Error => {
                            unreachable!("a leaf is exported on entry")
                        }
                    };
                    let id = self.types.intern(kind);
                    // 開いた節点の見分け(`on_cycle`)は、複合の節点が誤りの型に書き出されないことに頼る
                    debug_assert_ne!(
                        id,
                        self.types.error(),
                        "a compound node exports to the error type"
                    );
                    self.done.insert(rep, id);
                    if ty != rep {
                        self.done.insert(ty, id);
                    }
                }
            }
        }
        self.exported(root)
    }

    /// 表示のための書き出しで、`bare`の位置の節点`ty`に入れるかを返し、入るなら、表示がその節点の最初の子より前に
    /// 書く文字数の下限を予算から使う(`for_text`)。ほかの書き出しはいつも入る。
    fn spend(&mut self, ty: Ty, bare: bool) -> bool {
        let Some(left) = self.left else {
            return true;
        };
        if left == 0 {
            return false;
        }
        let cost = match self.table.shape(ty) {
            // 括弧の要る位置では`(`を書き、素の位置では何も書かずに引数から始める
            TyShape::Fn { .. } => usize::from(!bare),
            // 名前と、引数があれば最初の引数の前の` `
            TyShape::Con(id, args, rows) => {
                let name = self
                    .text_names
                    .map_or(1, |names| names.ty(*id).chars().count());
                name + usize::from(!args.is_empty() || !rows.is_empty())
            }
            _ => 1,
        };
        // 書き出した節点に当たったときの表示は、その値か、閉路の後ろの辺の`{error}`である。どちらも、使う文字数を
        // `{error}`の長さで抑えれば下限のままになる
        let cost = cost.min(ERROR_TEXT.chars().count());
        self.left = Some(left.saturating_sub(cost));
        true
    }

    /// ラベルを書き出す。型引数は、表示で括弧の要る位置に書く。
    pub fn label(&mut self, label: &Label) -> EffectLabel {
        EffectLabel {
            id: label.effect,
            args: label
                .args
                .iter()
                .map(|&arg| self.export_at(arg, false))
                .collect(),
        }
    }

    /// 書き出した子の型。子は先に歩き終えている。閉路の後ろの辺の子は`ty`の記録を持たないので、代表で引く。表示の
    /// ための書き出しが予算の外で訪ねなかった子は、誤りの型である。
    fn exported(&self, ty: Ty) -> TypeId {
        match self.done.get(&ty) {
            Some(&id) => id,
            None => match self.done.get(&self.table.resolve(ty)) {
                Some(&id) => id,
                None if self.left.is_some() => self.types.error(),
                None => unreachable!("a child is exported before its parent"),
            },
        }
    }

    /// 記録`id`を読んだ節点`node`が、まだ`Leave`に達していない複合の節点か。複合の節点の書き出しは誤りの型に
    /// ならないので、値で分かる。閉路を持ちうる表を書き出すのは、記録を引き継がない診断のための書き出しだけである。
    /// 解いた後の書き出し、`:type`の型の書き出し、記録を引き継ぐ書き出しは閉路のパスの後に走るので、閉路に出会うのは
    /// 内部の誤りである。そのときも誤りの型を返し、`cycle_seen`を立てる。書き出しの後で`finish_body`(`:type`)と
    /// `export_body`(解いた後。本体の検査の後半の書き出しもここで読む)が印を読み、E2005を積む
    /// (docs/implementation/architecture.mdの「`eml_types` の内部」)。
    fn on_cycle(&self, node: Ty, id: TypeId) -> bool {
        let open = id == self.types.error()
            && matches!(
                self.table.shapes[node.0 as usize],
                TyShape::Con(..) | TyShape::Tuple(_) | TyShape::Fn { .. }
            );
        if open && (self.kinds.is_some() || self.names.is_some() || self.stamp.is_some()) {
            self.table.cycle_seen.set(true);
        }
        open
    }

    fn arrow_lin(&mut self, lin: ArrowLin) -> Lin {
        match lin {
            ArrowLin::Known(Linearity::Unr) => Lin::Unr,
            ArrowLin::Known(Linearity::Lin) => Lin::Lin,
            ArrowLin::Var(var) => self.kind(var),
        }
    }

    /// 子を持たない代表を書き出す。
    fn leaf(&mut self, rep: Ty) -> TypeId {
        let table = self.table;
        match &table.shapes[rep.0 as usize] {
            TyShape::Var(var) => {
                if let Some(name) = self.names.and_then(|names| names.types.get(&rep)) {
                    return self.types.intern(TypeKind::Rigid(name.clone()));
                }
                let kind = self.kind(table.ty_vars[var.0 as usize].linearity);
                self.types.flexible(kind)
            }
            TyShape::Rigid(rigid) => {
                let info = &table.rigids[rigid.0 as usize];
                if info.region && self.erase_regions {
                    return self.types.unit();
                }
                let kind = match info.operation {
                    Some(kind) => TypeKind::OpVar(info.name.clone(), kind),
                    None => TypeKind::Rigid(info.name.clone()),
                };
                self.types.intern(kind)
            }
            TyShape::Error => self.types.error(),
            TyShape::Con(..) | TyShape::Tuple(_) | TyShape::Fn { .. } => {
                unreachable!("a compound node is walked")
            }
        }
    }

    /// 解決したrowを、ラベルの型引数を書き出した後で書く。
    fn row_type(&self, row: &Row) -> RowType {
        let effects = row
            .labels
            .iter()
            .map(|label| EffectLabel {
                id: label.effect,
                args: label.args.iter().map(|&arg| self.exported(arg)).collect(),
            })
            .collect();
        let tail = match row.tail {
            Tail::Closed => None,
            Tail::Var(tail) => match self.names {
                Some(names) => names
                    .rows
                    .get(&tail)
                    .map(|name| RowTail::Rigid(name.clone())),
                None => Some(match &self.table.row_vars[tail.0 as usize].rigid {
                    Some(name) => RowTail::Rigid(name.clone()),
                    None => RowTail::Flexible,
                }),
            },
            Tail::Error => Some(RowTail::Error),
        };
        RowType { effects, tail }
    }
}

/// rowのラベルの型引数。表示は括弧の要る位置に書く。
fn label_args(row: &Row) -> impl Iterator<Item = (Ty, bool)> + '_ {
    row.labels
        .iter()
        .flat_map(|label| &label.args)
        .map(|&arg| (arg, false))
}

/// `Enter`から`Leave`まで持つ、子より先に求めた矢印の線形性と解決したrow。
struct Pending {
    lin: Option<Lin>,
    rows: Vec<Row>,
}

#[cfg(test)]
impl Table<'_> {
    /// 単体テストが確かめる型の表示。テストごとに使い捨ての型の表に書き出す。
    pub fn show(&self, ty: Ty, program: &eml_hir::Program) -> String {
        let mut types = TypeStore::for_program(program);
        let names = program.names.view(None);
        let id = Exporter::for_text(self, &mut types, &names).export(ty);
        types.display(id, &names).to_string()
    }
}
