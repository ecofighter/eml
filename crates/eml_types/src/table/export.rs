use rustc_hash::FxHashMap;

use super::*;
use crate::kind::summary::BodyKinds;
use crate::walk::{PostOrder, Step};

/// 推論の表の型を型の表に書き出す。後の段階と診断の文言に渡す形で、解けていない型変数と row 変数は `_` として残す。
///
/// 使い方は2つある (docs/implementation/architecture.md の「`eml_types` の内部」)。
/// Kind を解く前の診断のための書き出し (`diagnostic`) は、決まっていない矢印を `Poly` に、決まらなかった型変数を
/// `Flexible(Poly)` にする。診断の表示は線形性を書かないので、文字列は変わらない。SCC を解いた後の書き出し (`solved`) は、
/// Kind 変数の値を `BodyKinds` から引く。
///
/// 推論の表は部分を共有するので、書き出した結果を `Ty` ごとに覚え、表の各節点を1回だけ書き出す。覚えるのは渡された
/// `Ty` とその代表の両方である。表を借りている間は表を変更できないので、覚えた結果が古くなることはない
/// (docs/implementation/architecture.md の「`eml_types` の内部」)。記録を表の大きさの配列にしないのは、診断のために
/// 短命の `Exporter` を何度も作っても、費用が書き出した節点の数に比例するようにするためである。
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
        if let Some(&id) = self.done.get(&root) {
            return id;
        }
        let table = self.table;
        let mut walk = PostOrder::new(root);
        let mut pending: Vec<Pending> = Vec::new();
        let mut children = Vec::new();
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(ty) => {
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
                    let label_args = |rows: &[Row], children: &mut Vec<Ty>| {
                        for label in rows.iter().flat_map(|row| &row.labels) {
                            children.extend(label.args.iter().copied());
                        }
                    };
                    match shape {
                        TyShape::Con(_, args, _) => {
                            children.extend(args.iter().copied());
                            label_args(&rows, &mut children);
                        }
                        TyShape::Tuple(elements) => children.extend(elements.iter().copied()),
                        TyShape::Fn { param, ret, .. } => {
                            children.push(*param);
                            label_args(&rows, &mut children);
                            children.push(*ret);
                        }
                        TyShape::Var(_) | TyShape::Rigid(_) | TyShape::Error => {
                            unreachable!("a leaf is exported on entry")
                        }
                    }
                    // 開いた節点の値。新しい型を作らない
                    self.done.insert(rep, self.types.error());
                    pending.push(Pending { lin, rows });
                    walk.expand(ty, children.drain(..));
                }
                Step::Leave(ty) => {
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

    pub fn label(&mut self, label: &Label) -> EffectLabel {
        EffectLabel {
            id: label.effect,
            args: label.args.iter().map(|&arg| self.export(arg)).collect(),
        }
    }

    /// 書き出した子の型。子は先に歩き終えている。閉路の後ろの辺の子は`ty`の記録を持たないので、代表で引く。
    fn exported(&self, ty: Ty) -> TypeId {
        match self.done.get(&ty) {
            Some(&id) => id,
            None => self.done[&self.table.resolve(ty)],
        }
    }

    /// 記録`id`を読んだ節点`node`が、まだ`Leave`に達していない複合の節点か。複合の節点の書き出しは誤りの型に
    /// ならないので、値で分かる。閉路を持ちうる表を書き出すのは診断のための書き出しだけである。解いた後の書き出しと
    /// `:type`の型の書き出しは閉路のパスの後に走るので、閉路に出会うのは内部の誤りである。そのときも誤りの型を
    /// 返し、`cycle_seen`を立てる。書き出しの後で`finish_body`(`:type`)と`export_body`(解いた後)が印を読み、
    /// E2005を積む(docs/implementation/architecture.mdの「`eml_types` の内部」)。
    fn on_cycle(&self, node: Ty, id: TypeId) -> bool {
        let open = id == self.types.error()
            && matches!(
                self.table.shapes[node.0 as usize],
                TyShape::Con(..) | TyShape::Tuple(_) | TyShape::Fn { .. }
            );
        if open && (self.kinds.is_some() || self.names.is_some()) {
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
        let id = Exporter::diagnostic(self, &mut types).export(ty);
        types.display(id, &program.names.view(None)).to_string()
    }
}
