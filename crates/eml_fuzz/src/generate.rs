//! `Choices`から、型の付くプログラムを作る。rowの規則、線形性、`multi`の操作をまたいで持つ値、型変数の範囲のように、
//! プログラムを断る言語の規則は、作り方がすべて守る。だから断られたプログラムは、コンパイラかこのファイルの誤りの報告
//! である。
//!
//! 仕事の量も作り方が抑える。関数は前に宣言した関数だけを呼び、再帰はリテラルから数え下ろし、`main`の文が届く呼び出し
//! と`multi`の操作の数は`cost`と`multi`が抑える。

use std::collections::BTreeSet;
use std::fmt::Write;
use std::rc::Rc;

use crate::choice::Choices;
use crate::layers::layers;
use crate::regions::regions;
use crate::ty::{Fun, Label, Names, Row, Subst, Ty, VAR, unify};

/// 中身の分からない閉包を呼ぶ費用。閉包と節の本体の費用の上限でもある。
const CLOSURE: u64 = 60;
const MAIN: u64 = 3000;
const MULTI: u32 = 6;

struct Data {
    lin: bool,
    show: bool,
    ctors: Vec<(String, Vec<Ty>)>,
    params: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Many {
    Never,
    Once,
    Multi,
}

struct Eff {
    param: bool,
    ops: Vec<Op>,
}

#[derive(Clone)]
struct Op {
    name: String,
    many: Many,
    arg: Ty,
    res: Ty,
}

#[derive(Clone)]
struct Sig {
    /// 再帰の呼び出しが、型変数に`Lin`の型を取る。矢印のKindは再帰の中で1つなので、部分適用の結果はどの呼ぶ側にも
    /// `once`になる。
    lin_rec: bool,
    name: String,
    /// 型変数ごとに、その値を`Lin`として扱うか。
    vars: Vec<bool>,
    params: Vec<Ty>,
    row: Row,
    ret: Ty,
    /// rowの変数が、`multi`の操作を持つrowになりうる。
    tail_multi: bool,
    /// 最初の引数は、大きくてもこの数から数え下ろす。
    fuel: Option<usize>,
    cost: u64,
    multi: u32,
}

/// 式を作る所で分かっていること。
#[derive(Clone)]
struct Cx {
    vars: Vec<(String, Ty)>,
    /// この所が持っていて、使い切る`Lin`の値。
    avail: Vec<(String, Ty)>,
    row: Row,
    /// 同じフレームの`Lin`の値のうち、作っている式の後まで生きるもの。
    held: usize,
    /// ほかのコードと並んで走るので、出力してはならない。
    quiet: bool,
    lin_vars: Rc<Vec<bool>>,
    tail_multi: bool,
    /// この番号より前の関数を呼んでよい。
    upto: usize,
    /// 定義している関数と、本体が自分をあと何回呼んでよいか。
    rec: Option<(usize, u32)>,
    cost: u64,
    cap: u64,
    multi: u32,
    multi_cap: u32,
    /// このラベル (内側が先) のhandlerがそろったら、すぐに呼ぶ関数。
    goal: Option<(usize, Vec<Label>)>,
}

/// トップレベルの関数の、名前、テキスト、中にある形。
pub struct Function {
    pub name: String,
    pub text: String,
    pub shapes: BTreeSet<&'static str>,
}

/// `text`から届く関数。
fn reached<'f>(functions: &'f [Function], text: &str) -> Vec<&'f Function> {
    let words = |text: &str| -> BTreeSet<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .map(String::from)
            .collect()
    };
    let mut seen = words(text);
    let mut out = Vec::new();
    // 関数が呼ぶのは、自分と前にある関数だけである
    for f in functions.iter().rev() {
        if seen.contains(&f.name) {
            seen.extend(words(&f.text));
            out.push(f);
        }
    }
    out.reverse();
    out
}

pub struct Program {
    pub text: String,
    /// `main`から届く関数にある形。
    pub shapes: BTreeSet<&'static str>,
}

pub struct Gen<'c> {
    c: &'c mut Choices,
    datas: Vec<Data>,
    effs: Vec<Eff>,
    sigs: Vec<Sig>,
    functions: Vec<Function>,
    names: Names,
    fresh: usize,
    /// 関数の値がどれも純粋にならないように、次のブロックは、できれば操作で始める。
    eager: bool,
    size: i32,
    scale: i32,
    /// 書いている関数が、関数を渡して自分を呼ぶ回数。どの枝の呼び出しも数える。
    growing: u32,
    /// 次の関数の値は分かっている型と照らされるので、引数に型は要らない。
    checked: bool,
    vars: Vec<(String, Ty)>,
    shapes: BTreeSet<&'static str>,
}

fn pad(ind: usize) -> String {
    " ".repeat(ind)
}

/// 100個のプログラムのうち、`layers`の関数を入れる数。
const LAYERS: usize = 35;

/// 100個のプログラムのうち、`regions`の式を入れる数。
const REGIONS: usize = 30;

/// 100個の`par`の子のうち、`()`のほかにも引数を待つ関数にする数。
const WAITING: usize = 15;

/// 関数を取る関数が、自分を呼んでよい所の数。`optimize`は、そこで渡す閉包ごとに関数を複製し、複製が渡す閉包ごとにまた
/// 複製する。kか所ならおよそk + k^2 + k^3 + k^4個になり、数十か所でコンパイラのメモリが足りなくなる
/// (docs/future/roadmap.mdの「フロントエンドとパス」の、閉包が育つ再帰関数の複製の項目)。
const GROWING: u32 = 3;

pub fn program(c: &mut Choices) -> Program {
    let mut g = Gen {
        c,
        datas: Vec::new(),
        effs: Vec::new(),
        sigs: Vec::new(),
        functions: Vec::new(),
        names: Names::default(),
        fresh: 0,
        eager: false,
        size: 0,
        scale: 1,
        growing: 0,
        checked: false,
        vars: Vec::new(),
        shapes: BTreeSet::new(),
    };
    g.program()
}

impl Gen<'_> {
    fn program(&mut self) -> Program {
        let concurrent = self.c.chance(25);
        let mut out = String::new();
        self.size = 20;
        self.scale = 1 + self.c.weighted(&[5, 3, 2]) as i32;
        for made in 0usize.. {
            if made >= 4 || !self.c.chance(60) {
                break;
            }
            let text = self.data();
            out += &text;
        }
        let first = self.effect();
        out += &first;
        for made in 0usize.. {
            if made >= 3 || !self.c.chance(55) {
                break;
            }
            let text = self.effect();
            out += &text;
        }
        self.functions.push(Function {
            name: "spin".into(),
            text: "spin : Int -> Int -> <Panic> Int\nspin n acc = if n == 0 then acc else spin (n - 1) ((acc * 31 + n) % 10007)\n\n".into(),
            shapes: BTreeSet::new(),
        });
        for made in 0usize.. {
            if made >= 2 * self.scale as usize || made > 0 && !self.c.chance(75) {
                break;
            }
            self.function();
        }
        let mut main = self.main(concurrent);
        if self.c.chance(LAYERS) {
            let (effects, functions, lines) = layers(self.c);
            out += &effects;
            self.functions.extend(functions);
            main = main.replacen("main () =\n", &format!("main () =\n{lines}"), 1);
        }
        if self.c.chance(REGIONS) {
            self.shape("regions");
            let (functions, lines) = regions(self.c);
            self.functions.extend(functions);
            main = main.replacen("main () =\n", &format!("main () =\n{lines}"), 1);
        }
        let mut shapes = std::mem::take(&mut self.shapes);
        for f in reached(&self.functions, &main) {
            out += &f.text;
            shapes.extend(&f.shapes);
        }
        out += &main;
        let mut head = String::new();
        for (used, line) in [
            (
                out.contains("Arena."),
                "import std.Arena (Arena, Heap, Ref, Region, NewArena (..), within, finish, ref, get, set)\n",
            ),
            (
                out.contains("Fail Int"),
                "import std.Fail (Fail, fail, to_result)\n",
            ),
            (out.contains("= par (fn"), "import std.Par (par)\n"),
            (out.contains("Par."), "import std.Par\n"),
            (concurrent, "import std.Async (Async)\n"),
            (out.contains("Chan."), "import std.Chan\n"),
        ] {
            if used {
                head += line;
            }
        }
        if !head.is_empty() {
            head.push('\n');
        }
        Program {
            text: head + &out,
            shapes,
        }
    }

    fn name(&mut self, prefix: &str) -> String {
        self.fresh += 1;
        format!("{prefix}{}", self.fresh)
    }

    fn shape(&mut self, shape: &'static str) {
        self.shapes.insert(shape);
    }

    // ---- 宣言 ----

    fn data(&mut self) -> String {
        let id = self.datas.len();
        let lin = self.c.chance(35);
        let params = self.c.below(2);
        let vars = vec![true; params];
        let mut ctors = Vec::new();
        for ctor in 0..1 + self.c.below(3) {
            let fields = (0..self.c.weighted(&[2, 5, 4, 2, 1, 1]))
                .map(|_| {
                    if ctor > 0 && self.c.chance(12) {
                        Ty::Data(id, (0..params).map(Ty::Var).collect())
                    } else {
                        self.ty(1, &vars, true, None)
                    }
                })
                .collect::<Vec<Ty>>();
            ctors.push((format!("K{id}{}", ["A", "B", "C"][ctor]), fields));
        }
        self.names.datas.push(format!("D{id}"));
        self.datas.push(Data {
            lin,
            show: true,
            ctors,
            params,
        });
        let show = !lin
            && self.datas[id]
                .ctors
                .iter()
                .flat_map(|c| &c.1)
                .all(|f| self.showable(f, true));
        self.datas[id].show = show;
        let mut out = format!(
            "data D{id}{}{} =\n",
            if params == 1 { " a" } else { "" },
            if lin { " : Lin" } else { "" }
        );
        for (name, fields) in &self.datas[id].ctors {
            write!(out, "  | {name}").unwrap();
            for field in fields {
                write!(out, " {}", field.atom(&self.names)).unwrap();
            }
            out.push('\n');
        }
        if show {
            out += "  deriving (Show)\n";
        }
        out + "\n"
    }

    fn effect(&mut self) -> String {
        let id = self.effs.len();
        let param = self.c.chance(35);
        let vars = vec![false; param as usize];
        let mut ops = Vec::new();
        for op in 0..1 + self.c.below(3) {
            let many = [Many::Once, Many::Never, Many::Multi][self.c.weighted(&[6, 3, 2])];
            let arg = self.ty(1, &vars, many != Many::Multi, None);
            let mut res = self.ty(1, &vars, many != Many::Multi, None);
            if param && op == 0 {
                res = Ty::Var(0);
            }
            if matches!(res, Ty::Fun(_)) {
                // 結果の矢印は、操作の矢印になってしまう
                res = Ty::Opt(Rc::new(res));
            }
            ops.push(Op {
                name: format!("op{id}{}", ["a", "b", "c"][op]),
                many,
                arg,
                res,
            });
        }
        self.names.effs.push(format!("E{id}"));
        let mut out = format!("effect E{id}{} where\n", if param { " a" } else { "" });
        for op in &ops {
            let (word, res) = match op.many {
                Many::Never => ("never ", "z".to_string()),
                Many::Once => ("", op.res.atom(&self.names)),
                Many::Multi => ("multi ", op.res.atom(&self.names)),
            };
            writeln!(
                out,
                "  {word}{} : {} -> {res}",
                op.name,
                op.arg.atom(&self.names)
            )
            .unwrap();
        }
        self.effs.push(Eff { param, ops });
        out + "\n"
    }

    // ---- 型 ----

    /// 無作為な型。`vars`は使える型変数 (その値が`Lin`か) で、`lin`なら`Lin`の型も選ぶ。関数の型のrowは`row`に収め
    /// る。
    fn ty(&mut self, depth: usize, vars: &[bool], lin: bool, row: Option<&Row>) -> Ty {
        let datas = self.datas.len();
        let deep = usize::from(depth > 0);
        for _ in 0..4 {
            let ty = match self.c.weighted(&[
                8,
                3,
                4,
                1,
                4 * deep,
                2 * deep,
                4 * deep,
                if datas > 0 { 7 * deep } else { 0 },
                4 * deep,
                if vars.is_empty() { 0 } else { 6 },
            ]) {
                0 => Ty::Int,
                1 => Ty::Bool,
                2 => Ty::Str,
                3 => Ty::Unit,
                4 => Ty::List(Rc::new(self.ty(depth - 1, vars, lin, row))),
                5 => Ty::Opt(Rc::new(self.ty(depth - 1, vars, lin, row))),
                6 => Ty::Tup(
                    (0..2 + self.c.weighted(&[6, 2, 1]))
                        .map(|_| self.ty(depth - 1, vars, lin, row))
                        .collect(),
                ),
                7 => {
                    let d = self.c.below(datas);
                    let args = (0..self.datas[d].params)
                        .map(|_| self.ty(0, vars, lin, None))
                        .collect();
                    Ty::Data(d, args)
                }
                8 => self.fun(depth, vars, lin, row),
                _ => Ty::Var(self.c.below(vars.len())),
            };
            if lin || !self.lin(&ty, vars) {
                return ty;
            }
        }
        Ty::Int
    }

    fn fun(&mut self, depth: usize, vars: &[bool], lin: bool, row: Option<&Row>) -> Ty {
        let count = 1 + self.c.weighted(&[5, 3, 1]);
        // 部分適用は、最後の1つより前の引数を持つ
        let args = (0..count)
            .map(|at| {
                if self.c.chance(35) {
                    Ty::Unit
                } else {
                    self.ty(depth - 1, vars, lin && at + 1 == count, None)
                }
            })
            .collect();
        let mut args: Vec<Ty> = args;
        let mut ret = self.ty(depth - 1, vars, lin, None);
        if self.c.chance(20) {
            // コンストラクタの型
            args.truncate(1);
            ret = Ty::Opt(Rc::new(args[0].clone()));
        }
        let mut row = match row {
            Some(row) => self.sub_row(row),
            None => Row {
                panic: true,
                ..Row::default()
            },
        };
        row.panic |= ret.has_var();
        let once = lin && self.c.chance(30);
        Ty::Fun(Rc::new(Fun {
            args,
            row,
            ret,
            once,
        }))
    }

    /// `row`に収まるrow。エフェクトごとに、先頭のいくつかのラベルを取る。
    fn sub_row(&mut self, row: &Row) -> Row {
        let mut out = row.clone();
        if self.c.chance(35) {
            return out;
        }
        out.labels.clear();
        let mut dropped = usize::MAX;
        for label in &row.labels {
            if label.eff != dropped && self.c.chance(50) {
                out.labels.push(label.clone());
            } else {
                dropped = label.eff;
            }
        }
        out.io &= self.c.chance(70);
        out.asy = false;
        out.panic &= !self.c.chance(8);
        out
    }

    fn lin(&self, ty: &Ty, vars: &[bool]) -> bool {
        match ty {
            Ty::List(t) | Ty::Opt(t) => self.lin(t, vars),
            Ty::Tup(ts) => ts.iter().any(|t| self.lin(t, vars)),
            Ty::Data(d, args) => {
                let data = &self.datas[*d];
                let sub = Subst {
                    vars: args.iter().cloned().map(Some).collect(),
                    tail: None,
                };
                data.lin
                    || data.ctors.iter().flat_map(|c| &c.1).any(|f| {
                        !matches!(f, Ty::Data(e, _) if e == d) && self.lin(&f.subst(&sub), vars)
                    })
            }
            Ty::Fun(f) => f.once,
            Ty::Var(v) => vars[*v],
            Ty::Task(_) => true,
            _ => false,
        }
    }

    fn showable(&self, ty: &Ty, var: bool) -> bool {
        match ty {
            Ty::Int | Ty::Bool | Ty::Str | Ty::Unit => true,
            Ty::List(t) | Ty::Opt(t) => self.showable(t, var),
            Ty::Tup(ts) => ts.iter().all(|t| self.showable(t, var)),
            Ty::Data(d, args) => self.datas[*d].show && args.iter().all(|t| self.showable(t, var)),
            Ty::Var(_) => var,
            Ty::Fun(_) | Ty::Task(_) | Ty::Chan(_) => false,
        }
    }

    fn eff_multi(&self, eff: usize) -> bool {
        eff < VAR && self.effs[eff].ops.iter().any(|op| op.many == Many::Multi)
    }

    fn multi(&self, row: &Row, tail_multi: bool) -> bool {
        row.labels.iter().any(|l| self.eff_multi(l.eff)) || row.tail && tail_multi
    }

    fn cx_lin(&self, cx: &Cx, ty: &Ty) -> bool {
        self.lin(ty, &cx.lin_vars)
    }

    fn cx_multi(&self, cx: &Cx, row: &Row) -> bool {
        self.multi(row, cx.tail_multi)
    }

    fn free(cx: &Cx) -> bool {
        cx.held == 0 && cx.avail.is_empty()
    }

    // ---- 関数 ----

    fn random_labels(&mut self, vars: &[bool]) -> Vec<Label> {
        let mut labels = Vec::new();
        for _ in 0..self.c.weighted(&[3, 4, 3, 2]) {
            // 同じエフェクトが2つあれば、`mask`の要る形になる
            let eff = match labels.last() {
                Some(Label { eff, .. }) if self.c.chance(40) => *eff,
                _ => self.c.below(self.effs.len()),
            };
            let arg = self.effs[eff].param.then(|| self.ty(1, vars, false, None));
            labels.push(Label { eff, arg });
        }
        labels.sort_by_key(|l| l.eff);
        labels
    }

    fn function(&mut self) {
        let index = self.sigs.len();
        let name = format!("f{index}");
        let vars: Vec<bool> = (0..self.c.weighted(&[5, 3, 1]))
            .map(|_| self.c.chance(50))
            .collect();
        let row = Row {
            labels: self.random_labels(&vars),
            io: self.c.chance(30),
            panic: true,
            asy: false,
            tail: self.c.chance(45),
        };
        let fuel = self.c.chance(50).then(|| 1 + self.c.below(5));
        let mut params = Vec::new();
        for _ in 0..1 + self.c.weighted(&[3, 4, 2]) {
            params.push(self.ty(2, &vars, true, Some(&row)));
        }
        for var in 0..vars.len() {
            let ty = if self.c.chance(70) {
                Ty::Var(var)
            } else {
                Ty::Tup(vec![Ty::Var(var), Ty::Int])
            };
            params.push(ty);
        }
        if row.tail {
            // 残ったラベルの下で走らせる関数
            let mut inner = row.clone();
            inner.labels.clear();
            for label in &row.labels {
                if inner.labels.len() < 2 && inner.first(label.eff).is_none() && self.c.chance(40) {
                    inner.labels.push(label.clone());
                }
            }
            if self.c.chance(35) {
                let label = self.random_labels(&vars);
                inner.labels.extend(label.into_iter().take(1));
                inner.sort();
            }
            let args = vec![if self.c.chance(60) {
                Ty::Unit
            } else {
                self.ty(0, &vars, false, None)
            }];
            let ret = self.ty(1, &vars, true, None);
            let once = self.c.chance(15);
            params.push(Ty::Fun(Rc::new(Fun {
                args,
                row: inner,
                ret,
                once,
            })));
        }
        if fuel.is_some() {
            params.insert(0, Ty::Int);
        }
        // 結果は、本体の持つものから作れなければならない
        let ret = match self.c.weighted(&[4, 3, usize::from(!vars.is_empty()) * 5]) {
            0 => self.ty(1, &[], true, Some(&row)),
            1 => match params.last() {
                Some(Ty::Fun(f)) => f.ret.clone(),
                Some(ty) => ty.clone(),
                None => Ty::Int,
            },
            _ => {
                let var = Ty::Var(self.c.below(vars.len()));
                if self.c.chance(50) {
                    var
                } else {
                    Ty::Tup(vec![var, Ty::Int])
                }
            }
        };
        let calls = if fuel.is_some_and(|f| f <= 3) && self.c.chance(25) {
            2
        } else {
            1
        };
        let times = match fuel {
            None => 1,
            Some(fuel) if calls == 1 => fuel as u64 + 1,
            Some(fuel) => 1 << (fuel + 1),
        };
        let sig = Sig {
            lin_rec: false,
            name: name.clone(),
            vars,
            params,
            row,
            ret,
            tail_multi: self.c.chance(60),
            fuel,
            cost: 0,
            multi: 0,
        };
        self.sigs.push(sig.clone());
        let mut cx = Cx {
            vars: Vec::new(),
            avail: Vec::new(),
            row: sig.row.clone(),
            held: 0,
            quiet: false,
            lin_vars: Rc::new(sig.vars.clone()),
            tail_multi: sig.tail_multi,
            upto: index,
            rec: None,
            cost: 0,
            cap: 1200 / times,
            multi: 0,
            multi_cap: MULTI / (times as u32).min(MULTI),
            goal: None,
        };
        let mut pats = String::new();
        for ty in &sig.params {
            let pat = self.param(&mut cx, ty);
            write!(pats, " {pat}").unwrap();
        }
        let head = Fun {
            args: sig.params.clone(),
            row: sig.row.clone(),
            ret: sig.ret.clone(),
            once: false,
        };
        let mut out = format!("{name} : {}\n", head.show(&self.names));
        self.size = 5 + self.c.below(10) as i32 * self.scale;
        self.growing = 0;
        if fuel.is_some() {
            let n = cx.vars[0].0.clone();
            let mut base = cx.clone();
            let last = self.block(&mut base, &sig.ret, 4);
            cx.rec = Some((index, calls));
            let step = self.block(&mut cx, &sig.ret, 4);
            cx.cost += base.cost;
            cx.multi += base.multi;
            write!(
                out,
                "{name}{pats} =\n  if {n} <= 0 then\n{last}\n  else\n{step}\n\n"
            )
            .unwrap();
        } else {
            let body = self.block(&mut cx, &sig.ret, 2);
            write!(out, "{name}{pats} =\n{body}\n\n").unwrap();
        }
        self.sigs[index].cost = (cx.cost + 2) * times;
        self.sigs[index].multi = cx.multi * times as u32;
        self.functions.push(Function {
            name,
            text: out,
            shapes: std::mem::take(&mut self.shapes),
        });
    }

    /// 引数を束縛し、そのパターンを返す。
    fn param(&mut self, cx: &mut Cx, ty: &Ty) -> String {
        if *ty == Ty::Unit {
            return "()".into();
        }
        if let (Ty::Tup(ts), true) = (ty, self.c.chance(25)) {
            let pats: Vec<String> = ts.iter().map(|t| self.param(cx, t)).collect();
            return format!("({})", pats.join(", "));
        }
        let name = self.name("x");
        self.bind(cx, name.clone(), ty.clone());
        name
    }

    fn bind(&mut self, cx: &mut Cx, name: String, ty: Ty) {
        if self.cx_lin(cx, &ty) {
            cx.avail.push((name, ty));
        } else {
            cx.vars.push((name, ty));
        }
    }

    fn main(&mut self, concurrent: bool) -> String {
        let row = Row {
            io: true,
            panic: true,
            asy: concurrent,
            ..Row::default()
        };
        let mut out = format!("main : Unit -> {}Unit\nmain () =\n", row.show(&self.names));
        let mut cx = Cx {
            vars: Vec::new(),
            avail: Vec::new(),
            row,
            held: 0,
            quiet: false,
            lin_vars: Rc::new(Vec::new()),
            tail_multi: false,
            upto: self.sigs.len(),
            rec: None,
            cost: 0,
            cap: MAIN,
            multi: 0,
            multi_cap: MULTI,
            goal: None,
        };
        for made in 0usize.. {
            // まだどこからも呼んでいない関数を、最後のものから呼ぶ
            let live: Vec<&str> = reached(&self.functions, &out)
                .iter()
                .map(|f| f.name.as_str())
                .collect();
            let dead = self
                .sigs
                .iter()
                .rposition(|s| !live.contains(&s.name.as_str()));
            if made >= 2 * self.scale as usize || made > 0 && dead.is_none() && !self.c.chance(80) {
                break;
            }
            self.size = 4 + self.c.below(8) as i32 * self.scale;
            cx.cost = 0;
            cx.multi = 0;
            let mut lines = Vec::new();
            if concurrent && self.c.chance(60) {
                self.concurrent(&mut cx, 2, &mut lines);
            }
            let mut ty = Ty::Int;
            for _ in 0..4 {
                let new = self.ty(2, &[], false, None);
                if self.showable(&new, false) {
                    ty = new;
                    break;
                }
            }
            if !self.sigs.is_empty() && (dead.is_some() || self.c.chance(85)) {
                let sig = dead.unwrap_or_else(|| self.c.below(self.sigs.len()));
                cx.goal = Some((sig, self.goal_labels(sig)));
            }
            let text = if cx.goal.as_ref().is_some_and(|g| !g.1.is_empty()) || self.c.chance(80) {
                self.handle(&mut cx, &ty, 2)
            } else {
                None
            };
            let text = match text {
                Some(text) => text,
                None => self.complex(&mut cx, &ty, 2),
            };
            cx.goal = None;
            let r = self.name("r");
            lines.push(format!("  let {r} = {text}"));
            lines.push(format!("  println (show ({r} : {}))", ty.show(&self.names)));
            cx.vars.push((r, ty));
            if self.c.chance(25) {
                self.twice(&mut cx, 2, &mut lines);
            }
            while let Some(v) = cx.avail.pop() {
                self.consume(&mut cx, v, 2, &mut lines);
            }
            out += &lines.join("\n");
            out.push('\n');
        }
        out + "  println \"end\"\n"
    }

    /// シグネチャのラベルに、選んだ型を入れたもの。
    fn goal_labels(&mut self, sig: usize) -> Vec<Label> {
        let vars = self.sigs[sig].vars.clone();
        let args: Vec<Option<Ty>> = vars
            .iter()
            .map(|_| Some(self.ty(1, &[], false, None)))
            .collect();
        let sub = Subst {
            vars: args,
            tail: None,
        };
        let mut labels = self.sigs[sig].row.subst(&sub).labels;
        if self.sigs[sig].row.tail && self.c.chance(70) {
            // 引数が起こす操作は、関数の中のhandlerを通り過ぎる
            labels.extend(self.random_labels(&[]));
        }
        labels
    }

    // ---- ブロック ----

    /// `ind`桁から始まり、型が`ty`で、`cx.avail`をすべて使い切るブロックの行。
    fn block(&mut self, cx: &mut Cx, ty: &Ty, ind: usize) -> String {
        let vars = cx.vars.len();
        let row = cx.row.clone();
        let mut lines = Vec::new();
        if std::mem::take(&mut self.eager) {
            let ty = self.local_ty(cx, 1);
            if let Some((text, ty)) = self.perform(cx, None, &ty, ind, 1) {
                let text = self.annotated(text, &ty);
                self.let_line(cx, text, ty, ind, &mut lines);
            }
        }
        if let Some((sig, labels)) = cx.goal.take() {
            if labels.is_empty() {
                self.call_stmt(cx, sig, ind, &mut lines);
            } else {
                let ty = self.local_ty(cx, 1);
                let owned = std::mem::take(&mut cx.avail);
                cx.held += owned.len();
                cx.goal = Some((sig, labels));
                let text = self.handle(cx, &ty, ind);
                cx.goal = None;
                cx.held -= owned.len();
                cx.avail = owned;
                if let Some(text) = text {
                    self.let_line(cx, text, ty, ind, &mut lines);
                }
            }
        }
        for made in 0usize.. {
            if self.size <= 0 || made >= 4 || !self.c.chance(58) {
                break;
            }
            self.stmt(cx, ind, &mut lines);
        }
        if let Some((sig, left)) = cx.rec
            && left > 0
        {
            self.call_stmt(cx, sig, ind, &mut lines);
        }
        let complex = self.size > 0 && self.c.chance(45);
        let tail = if complex {
            self.complex(cx, ty, ind)
        } else {
            let before = cx.avail.len();
            let tail = self.expr(cx, ty, ind, 2);
            let used = before - cx.avail.len();
            cx.held += used;
            while let Some(v) = cx.avail.pop() {
                self.consume(cx, v, ind, &mut lines);
            }
            cx.held -= used;
            tail
        };
        while let Some(v) = cx.avail.pop() {
            // 複雑な形をやめて式に戻したときに残ったものだけ
            lines.push(format!("{}drop {}", pad(ind), v.0));
        }
        lines.push(format!("{}{tail}", pad(ind)));
        cx.vars.truncate(vars);
        cx.row = row;
        lines.join("\n")
    }

    /// `=`か`->`の後のブロック。短い1行なら、同じ行に置く。
    fn body(&mut self, cx: &mut Cx, ty: &Ty, ind: usize) -> String {
        let block = self.block(cx, ty, ind);
        if !block.contains('\n') && block.len() < 100 {
            format!(" {}", block.trim_start())
        } else {
            format!("\n{block}")
        }
    }

    fn let_line(&mut self, cx: &mut Cx, text: String, ty: Ty, ind: usize, lines: &mut Vec<String>) {
        let name = self.name("v");
        lines.push(format!("{}let {name} = {text}", pad(ind)));
        self.bind(cx, name, ty);
    }

    fn annotated(&mut self, text: String, ty: &Ty) -> String {
        if ty.printable() && (text.starts_with("(fn") || self.c.chance(50)) {
            format!("({text} : {})", ty.show(&self.names))
        } else {
            text
        }
    }

    /// 新しい型に書いてよい型変数。その値は`panic`から作ることもある。
    fn vars_here(cx: &Cx) -> Vec<bool> {
        if cx.row.panic {
            cx.lin_vars.to_vec()
        } else {
            Vec::new()
        }
    }

    fn local_ty(&mut self, cx: &Cx, depth: usize) -> Ty {
        let vars = Self::vars_here(cx);
        let mut row = cx.row.clone();
        row.io &= !cx.quiet;
        self.ty(depth, &vars, true, Some(&row))
    }

    fn stmt(&mut self, cx: &mut Cx, ind: usize, lines: &mut Vec<String>) {
        self.size -= 1;
        let io = cx.row.io && !cx.quiet;
        let performs = cx.row.labels.len().min(2);
        match self.c.weighted(&[
            4,
            if io { 4 } else { 0 },
            4,
            if cx.avail.is_empty() { 0 } else { 7 },
            if cx.upto > 0 { 8 } else { 0 },
            4 * performs,
            2,
            3,
            3,
            2,
            if cx.row.panic { 3 } else { 0 },
            if cx.row.asy { 5 } else { 0 },
            if cx.upto > 0 { 7 } else { 0 },
            if cx
                .vars
                .iter()
                .any(|(_, t)| matches!(t, Ty::Fun(f) if f.row.within(&cx.row).is_some()))
            {
                14
            } else {
                0
            },
            4 * performs + 1,
        ]) {
            0 => {
                let ty = self.local_ty(cx, 2);
                let text = self.expr(cx, &ty, ind, 3);
                let text = self.annotated(text, &ty);
                self.let_line(cx, text, ty, ind, lines);
            }
            1 => {
                let ty = [Ty::Int, Ty::Str, Ty::Bool][self.c.below(3)].clone();
                let text = self.expr(cx, &ty, ind, 2);
                let tag = self.name("p");
                lines.push(format!("{}println (\"{tag} \" ++ show {text})", pad(ind)));
            }
            2 => {
                let ty = self.local_ty(cx, 1);
                let outer = std::mem::take(&mut cx.avail);
                let split = if outer.is_empty() {
                    0
                } else {
                    self.c.below(outer.len() + 1)
                };
                let (inner, kept) = outer.split_at(split);
                cx.avail = inner.to_vec();
                cx.held += kept.len();
                let text = self.complex(cx, &ty, ind);
                cx.held -= kept.len();
                let left = std::mem::take(&mut cx.avail);
                cx.avail = kept.to_vec();
                cx.avail.extend(left);
                self.let_line(cx, text, ty, ind, lines);
            }
            3 => {
                let v = if cx.avail.len() > 1 && self.c.chance(40) {
                    Self::pair(cx)
                } else {
                    let at = self.c.below(cx.avail.len());
                    cx.avail.remove(at)
                };
                self.consume(cx, v, ind, lines);
            }
            4 => {
                let sig = self.c.below(cx.upto);
                self.call_stmt(cx, sig, ind, lines);
            }
            5 => {
                let states: Vec<usize> = cx
                    .row
                    .labels
                    .iter()
                    .filter(|l| l.eff >= VAR)
                    .map(|l| l.eff - VAR)
                    .filter(|&v| Self::makeable(cx, std::slice::from_ref(&self.vars[v].1)))
                    .collect();
                if !states.is_empty() && self.c.chance(50) {
                    let (name, ty) = self.vars[*self.c.pick(&states)].clone();
                    let text = self.expr(cx, &ty, ind, 2);
                    lines.push(format!("{}{name} <- {text}", pad(ind)));
                    return;
                }
                let ty = self.local_ty(cx, 1);
                if let Some((text, ty)) = self.perform(cx, None, &ty, ind, 2) {
                    let text = self.annotated(text, &ty);
                    self.let_line(cx, text, ty, ind, lines);
                }
            }
            6 => self.local_loop(cx, ind, lines),
            7 => self.twice(cx, ind, lines),
            8 => {
                let vars = Self::vars_here(cx);
                let row = cx.row.clone();
                let ty = self.fun(1, &vars, true, Some(&row));
                let text = self.expr(cx, &ty, ind, 2);
                let text = self.annotated(text, &ty);
                self.let_line(cx, text, ty, ind, lines);
            }
            14 => self.unknown_calls(cx, ind, lines),
            9 => self.var(cx, ind, lines),
            10 => self.par(cx, ind, lines),
            11 => self.concurrent(cx, ind, lines),
            12 => {
                let sig = self.c.below(cx.upto);
                self.partial_stmt(cx, sig, ind, lines);
            }
            _ => {
                let rets: Vec<Ty> = cx
                    .vars
                    .iter()
                    .filter_map(|(_, t)| match t {
                        Ty::Fun(f) if f.row.within(&cx.row).is_some() => Some(f.ret.clone()),
                        _ => None,
                    })
                    .collect();
                let ret = self.c.pick(&rets).clone();
                if let Some(text) = self.call_value(cx, &ret, ind, 2) {
                    self.let_line(cx, text, ret, ind, lines);
                }
            }
        }
    }

    /// `f`の引数の一部を渡す`let v = f a b`。
    fn partial_stmt(&mut self, cx: &mut Cx, s: usize, ind: usize, lines: &mut Vec<String>) {
        let sig = self.sigs[s].clone();
        let count = sig.params.len();
        if count < 2
            || sig.lin_rec
            || sig.cost > CLOSURE * 5
            || sig.multi > 1
            || cx.quiet && sig.row.io
            || cx.cost + sig.cost > cx.cap
        {
            return;
        }
        let split = 1 + self.c.below(count - 1);
        let mut sub = Subst {
            vars: vec![None; sig.vars.len()],
            tail: None,
        };
        let row = Row {
            asy: false,
            ..cx.row.clone()
        };
        if !self.instantiate_row(&sig, &row, &mut sub, None) || !self.fill(cx, &sig, &mut sub) {
            return;
        }
        let params: Vec<Ty> = sig.params.iter().map(|p| p.subst(&sub)).collect();
        if !Self::makeable(cx, &params[..split]) {
            return;
        }
        cx.cost += sig.cost;
        self.shape("partial application");
        let args = self.arguments(cx, &sig, &params[..split], ind, 2);
        let f = Fun {
            args: params[split..].to_vec(),
            row: sig.row.subst(&sub),
            ret: sig.ret.subst(&sub),
            once: params[..split].iter().any(|p| self.cx_lin(cx, p)),
        };
        // 後の矢印は、前の引数も持つ
        if params[split..count - 1].iter().any(|p| self.cx_lin(cx, p)) && !f.once {
            let name = self.name("v");
            lines.push(format!(
                "{}let {name} = {} {}",
                pad(ind),
                sig.name,
                args.join(" ")
            ));
            return;
        }
        let ty = Ty::Fun(Rc::new(f));
        self.let_line(
            cx,
            format!("{} {}", sig.name, args.join(" ")),
            ty,
            ind,
            lines,
        );
    }

    /// ブロックの持つ`Lin`の値を1つ使い切る。
    fn consume(
        &mut self,
        cx: &mut Cx,
        (name, ty): (String, Ty),
        ind: usize,
        lines: &mut Vec<String>,
    ) {
        self.size -= 1;
        let drop = format!("{}drop {name}", pad(ind));
        if self.size < -200 || !self.c.chance(85) {
            lines.push(drop);
            return;
        }
        match &ty {
            Ty::Fun(f)
                if f.row.within(&cx.row).is_some()
                    && Self::makeable(cx, &f.args)
                    && self.affordable(cx, &f.row) =>
            {
                self.shape("once");
                let mut text = name;
                for arg in &f.args {
                    // 引数を作る間、閉包を持っている
                    cx.held += 1;
                    let arg = self.expr(cx, arg, ind, 1);
                    cx.held -= 1;
                    write!(text, " {arg}").unwrap();
                }
                self.let_line(cx, text, f.ret.clone(), ind, lines);
            }
            Ty::Tup(ts) if self.c.chance(40) => {
                let pats: Vec<String> = ts
                    .iter()
                    .map(|t| {
                        let name = self.name("t");
                        self.bind(cx, name.clone(), t.clone());
                        name
                    })
                    .collect();
                lines.push(format!("{}let ({}) = {name}", pad(ind), pats.join(", ")));
            }
            Ty::Tup(_) | Ty::Data(..) | Ty::Opt(_) | Ty::List(_) => {
                if matches!(ty, Ty::Tup(_)) {
                    self.shape("lin tuple match");
                }
                let ret = self.local_ty(cx, 1);
                let owned = std::mem::take(&mut cx.avail);
                cx.held += owned.len();
                let text = self.matching(cx, &ret, ind, name, &ty);
                cx.held -= owned.len();
                cx.avail = owned;
                self.let_line(cx, text, ret, ind, lines);
            }
            Ty::Task(t) if cx.row.asy && cx.row.io && cx.row.panic => {
                self.let_line(cx, format!("Async.await {name}"), (**t).clone(), ind, lines);
            }
            _ => lines.push(drop),
        }
    }

    /// 関数の値をここで呼んでよいなら、その費用を引く。
    fn affordable(&mut self, cx: &mut Cx, row: &Row) -> bool {
        let multi = self.cx_multi(cx, row);
        if multi && !Self::free(cx)
            || row.io && cx.quiet
            || cx.cost + CLOSURE > cx.cap
            || cx.multi + u32::from(multi) > cx.multi_cap
        {
            return false;
        }
        cx.cost += CLOSURE;
        cx.multi += u32::from(multi);
        true
    }

    fn call_stmt(&mut self, cx: &mut Cx, sig: usize, ind: usize, lines: &mut Vec<String>) {
        if let Some((text, ty)) = self.call(cx, sig, None, ind, 2) {
            self.let_line(cx, text, ty, ind, lines);
        }
    }

    fn local_loop(&mut self, cx: &mut Cx, ind: usize, lines: &mut Vec<String>) {
        let ty = self.local_ty(cx, 1);
        let functions = ty.any(&mut |t| matches!(t, Ty::Fun(_)));
        if self.cx_lin(cx, &ty) || !cx.row.panic || functions && !ty.printable() {
            return;
        }
        let (go, n, acc) = (self.name("go"), self.name("n"), self.name("acc"));
        let times = 2 + self.c.below(3) as u64;
        let mut inner = cx.clone();
        inner.avail.clear();
        inner.held = 0;
        inner.rec = None;
        inner.cost = 0;
        inner.multi = 0;
        inner.cap = (cx.cap.saturating_sub(cx.cost)) / (times + 1);
        inner.multi_cap = (cx.multi_cap - cx.multi) / (times as u32 + 1);
        if self.cx_multi(cx, &cx.row) && !Self::free(cx) {
            return;
        }
        inner.vars.push((n.clone(), Ty::Int));
        inner.vars.push((acc.clone(), ty.clone()));
        let p = pad(ind);
        let tail = self.c.chance(60);
        let mut step = Vec::new();
        for made in 0usize.. {
            if made >= 2 || !self.c.chance(50) {
                break;
            }
            self.stmt(&mut inner, ind + 4, &mut step);
        }
        while let Some(v) = inner.avail.pop() {
            step.push(format!("{p}    drop {}", v.0));
        }
        if !tail {
            let r = self.name("r");
            step.push(format!("{p}    let {r} = {go} ({n} - 1) {acc}"));
            inner.vars.push((r, ty.clone()));
        }
        let last = self.expr(&mut inner, &ty, ind + 4, 2);
        while let Some(v) = inner.avail.pop() {
            step.push(format!("{p}    drop {}", v.0));
        }
        step.push(if tail {
            format!("{p}    {go} ({n} - 1) {last}")
        } else {
            format!("{p}    {last}")
        });
        // 型を書かないと、`once`の関数として使ったときに、たまる値も`once`になる
        let param = if functions {
            format!("({acc} : {})", ty.show(&self.names))
        } else {
            acc.clone()
        };
        lines.push(format!(
            "{p}let {go} {n} {param} =\n{p}  if {n} <= 0 then {acc} else\n{}",
            step.join("\n")
        ));
        cx.cost += inner.cost * (times + 1);
        cx.multi += inner.multi * (times as u32 + 1);
        let init = self.expr(cx, &ty, ind, 1);
        self.let_line(cx, format!("{go} {times} {init}"), ty, ind, lines);
    }

    /// リストから取り出した関数の値を呼ぶ。どのパスにも、どの関数かは分からない。
    fn unknown_calls(&mut self, cx: &mut Cx, ind: usize, lines: &mut Vec<String>) {
        let ty = self.local_ty(cx, 1);
        if self.cx_lin(cx, &ty) || matches!(ty, Ty::Fun(_)) || !ty.printable() {
            return;
        }
        let f = Rc::new(Fun {
            args: vec![Ty::Unit],
            row: cx.row.clone(),
            ret: ty.clone(),
            once: false,
        });
        let count = 1 + self.c.below(3);
        for _ in 0..count {
            if !self.affordable(cx, &f.row) {
                return;
            }
        }
        let owned = std::mem::take(&mut cx.avail);
        let values: Vec<String> = (0..count)
            .map(|_| self.function_value(cx, &f, ind, 1))
            .collect();
        let init = self.expr(cx, &ty, ind, 1);
        cx.avail = owned;
        let (go, fs, acc, g) = (
            self.name("go"),
            self.name("fs"),
            self.name("acc"),
            self.name("g"),
        );
        let p = pad(ind);
        let next = if self.c.chance(50) {
            format!("{go} rest ({g} ())")
        } else {
            let r = self.name("r");
            format!("\n{p}      let {r} = {go} rest {acc}\n{p}      {g} ()")
        };
        lines.push(format!(
            "{p}let {go} {fs} {acc} = match {fs} with\n{p}  | [] -> {acc}\n{p}  | {g} :: rest -> {next}"
        ));
        self.let_line(
            cx,
            format!("{go} [{}] {init}", values.join(", ")),
            ty,
            ind,
            lines,
        );
    }

    /// 1つの値を2回分解し、両方で同じ位置を使う。
    fn twice(&mut self, cx: &mut Cx, ind: usize, lines: &mut Vec<String>) {
        let mut found = Vec::new();
        for (name, ty) in &cx.vars {
            for (ctor, fields) in self.ctors_of(ty) {
                for (at, field) in fields.iter().enumerate() {
                    if !matches!(field, Ty::Int | Ty::Bool | Ty::Unit) {
                        let pats: Vec<&str> = (0..fields.len())
                            .map(|i| if i == at { "s" } else { "_" })
                            .collect();
                        let pat = if ctor.is_empty() {
                            format!("({})", pats.join(", "))
                        } else {
                            format!("{ctor} {}", pats.join(" "))
                        };
                        let total = self.ctors_of(ty).len() == 1;
                        if total || Self::makeable(cx, std::slice::from_ref(field)) {
                            found.push((name.clone(), pat, field.clone(), total));
                        }
                    }
                }
            }
        }
        if found.is_empty() || !cx.row.panic {
            return;
        }
        let (name, pat, field, total) = self.c.pick(&found).clone();
        let mut sum = Vec::new();
        for _ in 0..2 {
            let p = pad(ind);
            let mut text = format!("match {name} with\n{p}  | {pat} -> s");
            if !total {
                // 走る腕は1つだけなので、ブロックの持つ値を使い切ってはならない
                let owned = std::mem::take(&mut cx.avail);
                cx.held += owned.len();
                let other = self.expr(cx, &field, ind + 2, 1);
                cx.held -= owned.len();
                cx.avail = owned;
                write!(text, "\n{p}  | _ -> {other}").unwrap();
            }
            let v = self.name("v");
            lines.push(format!("{p}let {v} = {text}"));
            cx.vars.push((v.clone(), field.clone()));
            sum.push(self.number(&v, &field, 2));
        }
        // 数は両方の値の中から来るので、どちらも消せない
        if !matches!(field, Ty::Fun(_) | Ty::Var(_) | Ty::Chan(_)) {
            self.shape("taken apart twice");
        }
        let sum = sum.join(" - ");
        lines.push(if cx.row.io && !cx.quiet {
            format!("{}println (show ({sum}))", pad(ind))
        } else {
            let v = self.name("v");
            format!(
                "{0}let {v} = if ({sum}) == 77 then panic \"stuck\" else ()",
                pad(ind)
            )
        });
    }

    /// 値`v`から作る`Int`。型が許せば中から取る。
    fn number(&mut self, v: &str, ty: &Ty, depth: usize) -> String {
        match ty {
            Ty::Int => v.into(),
            Ty::Bool => format!("(if {v} then 1 else 2)"),
            Ty::Str => format!("(if {v} == \"s0\" then 3 else 4)"),
            Ty::List(t) => {
                let x = self.name("x");
                let of = self.number(&x, t, depth.saturating_sub(1));
                format!("(match {v} with | [] -> 5 | {x} :: _ -> 6 + {of})")
            }
            Ty::Tup(_) | Ty::Data(..) | Ty::Opt(_) if depth > 0 => {
                let mut out = format!("(match {v} with");
                for (ctor, fields) in self.ctors_of(ty) {
                    let names: Vec<String> = fields.iter().map(|_| self.name("x")).collect();
                    write!(out, " | {} -> 7", ctor_text(&ctor, &names)).unwrap();
                    for (name, field) in names.iter().zip(&fields) {
                        write!(out, " + {}", self.number(name, field, depth - 1)).unwrap();
                    }
                }
                out + ")"
            }
            _ => "8".into(),
        }
    }

    fn var(&mut self, cx: &mut Cx, ind: usize, lines: &mut Vec<String>) {
        if cx.held > 0 && self.cx_multi(cx, &cx.row) {
            return;
        }
        let vars = Self::vars_here(cx);
        let ty = self.ty(1, &vars, false, None);
        let name = self.name("m");
        let init = self.expr(cx, &ty, ind, 1);
        let init = self.annotated(init, &ty);
        lines.push(format!("{}var {name} = {init}", pad(ind)));
        cx.row.push_front(Label {
            eff: VAR + self.vars.len(),
            arg: None,
        });
        self.vars.push((name, ty));
    }

    fn par(&mut self, cx: &mut Cx, ind: usize, lines: &mut Vec<String>) {
        if cx.cost + 200 > cx.cap {
            return;
        }
        cx.cost += 200;
        let mut parts = Vec::new();
        for _ in 0..2 {
            let (text, ty) = if self.c.chance(WAITING) {
                self.waiting_child(cx, ind + 2)
            } else {
                let ty = self.local_ty(cx, 1);
                let row = Row {
                    panic: true,
                    ..Row::default()
                };
                (self.child(cx, row, &ty, ind + 2, false), ty)
            };
            // 2つ目の子を作る間、1つ目の子の閉包を持っている。作ることは何の操作も起こさない
            parts.push((text, ty));
        }
        let names: Vec<String> = parts.iter().map(|_| self.name("c")).collect();
        lines.push(format!(
            "{}let ({}, {}) = Par.par {} {}",
            pad(ind),
            names[0],
            names[1],
            parts[0].0,
            parts[1].0
        ));
        for (name, (_, ty)) in names.into_iter().zip(parts) {
            self.bind(cx, name, ty);
        }
    }

    /// `()`のほかにも引数を待つ関数と、それに`()`を適用した値の型。`par`の子としては部分適用になるだけなので、本体の操作は
    /// `par`の外で、値を呼ぶ所のhandlerに届く。
    fn waiting_child(&mut self, cx: &mut Cx, ind: usize) -> (String, Ty) {
        let row = Row {
            io: false,
            asy: false,
            ..cx.row.clone()
        };
        let ty = self.fun(1, &Self::vars_here(cx), false, Some(&row));
        let Ty::Fun(rest) = &ty else {
            unreachable!("`fun` makes the type of a function")
        };
        let mut child = Fun::clone(rest);
        child.args.insert(0, Ty::Unit);
        self.shape("waiting par child");
        (self.function_value(cx, &Rc::new(child), ind, 1), ty)
    }

    /// 子かタスクの関数。ここの`Lin`の値をいくつか持っていくことがある。
    fn child(&mut self, cx: &mut Cx, row: Row, ty: &Ty, ind: usize, asy: bool) -> String {
        let taken = self.take_some(cx);
        let mut inner = Cx {
            avail: taken,
            row: Row { asy, ..row },
            held: 0,
            quiet: true,
            rec: None,
            cost: 0,
            cap: CLOSURE * 3,
            multi: 0,
            multi_cap: 1,
            goal: None,
            ..cx.clone()
        };
        let mut text = String::from("(fn () ->\n");
        if self.c.chance(60) {
            // forkをほかのworkerに渡すまでの拍より多い、関数の入口
            writeln!(text, "{}let _ = spin 5000 1", pad(ind + 2)).unwrap();
        }
        text += &self.block(&mut inner, ty, ind + 2);
        text + ")"
    }

    fn take_some(&mut self, cx: &mut Cx) -> Vec<(String, Ty)> {
        let mut taken = Vec::new();
        let mut at = 0;
        while at < cx.avail.len() {
            if self.c.chance(40) {
                taken.push(cx.avail.remove(at));
            } else {
                at += 1;
            }
        }
        taken
    }

    fn concurrent(&mut self, cx: &mut Cx, ind: usize, lines: &mut Vec<String>) {
        if cx.cost + 200 > cx.cap || !cx.row.io {
            return;
        }
        cx.cost += 200;
        let row = Row {
            io: true,
            panic: true,
            asy: true,
            ..Row::default()
        };
        let ty = self.local_ty(cx, 1);
        let p = pad(ind);
        if self.c.chance(50) {
            let text = self.child(cx, row, &ty, ind + 2, true);
            self.let_line(
                cx,
                format!("Async.start {text}"),
                Ty::Task(Rc::new(ty)),
                ind,
                lines,
            );
            return;
        }
        let item = self.local_ty(cx, 1);
        let lin = self.cx_lin(cx, &item);
        let chan = self.name("ch");
        let of = Ty::Chan(Rc::new(item.clone()));
        if of.printable() {
            lines.push(format!(
                "{p}let {chan} = (Chan.new {} : {})",
                self.c.below(3),
                of.show(&self.names)
            ));
        } else {
            lines.push(format!("{p}let {chan} = Chan.new {}", self.c.below(3)));
        }
        let count = 1 + self.c.below(3);
        let send = |g: &mut Self, cx: &mut Cx, ind: usize, lines: &mut Vec<String>| {
            for _ in 0..count {
                let text = g.expr(cx, &item, ind, 2);
                let s = g.name("s");
                lines.push(format!("{}let {s} = Chan.send {text} {chan}", pad(ind)));
                if lin {
                    lines.push(format!("{}drop {s}", pad(ind)));
                }
            }
            lines.push(format!("{}Chan.close {chan}", pad(ind)));
        };
        let receive = |g: &mut Self, cx: &mut Cx, ind: usize, lines: &mut Vec<String>| {
            for _ in 0..count + 1 {
                g.let_line(
                    cx,
                    format!("Chan.recv {chan}"),
                    Ty::Opt(Rc::new(item.clone())),
                    ind,
                    lines,
                );
            }
        };
        let out = self.c.chance(50);
        let taken = self.take_some(cx);
        let mut inner = Cx {
            avail: taken,
            row,
            held: 0,
            quiet: true,
            rec: None,
            cost: 0,
            cap: CLOSURE * 3,
            multi: 0,
            multi_cap: 1,
            goal: None,
            ..cx.clone()
        };
        let mut body = Vec::new();
        if out {
            send(self, &mut inner, ind + 4, &mut body);
        } else {
            receive(self, &mut inner, ind + 4, &mut body);
        }
        body.push(self.block(&mut inner, &ty, ind + 4));
        let task = self.name("v");
        lines.push(format!(
            "{p}let {task} = Async.start (fn () ->\n{})",
            body.join("\n")
        ));
        cx.held += 1;
        if out {
            receive(self, cx, ind, lines);
        } else {
            send(self, cx, ind, lines);
        }
        // ここで初めて待つ。これより前は、タスクがこちらを待っていることがある
        cx.held -= 1;
        cx.avail.push((task, Ty::Task(Rc::new(ty))));
    }

    // ---- 数行の形 ----

    /// `ind`桁から始まる`if`、`match`、`handle`、`try_panic`か、ふつうの式。`cx.avail`に値を残すことがある。
    #[allow(clippy::collapsible_match)] // ガードにすると、最後の腕に落ちる
    fn complex(&mut self, cx: &mut Cx, ty: &Ty, ind: usize) -> String {
        // 型について分かっているのはこの式のことで、中の式のことではない
        self.checked = false;
        self.size -= 1;
        let p = pad(ind);
        if self.size > 0 {
            match self
                .c
                .weighted(&[2, 3, 5, 6, if cx.row.panic { 1 } else { 0 }])
            {
                1 => {
                    let cond = self.expr(cx, &Ty::Bool, ind, 2);
                    let mut other = cx.clone();
                    let yes = self.block(cx, ty, ind + 4);
                    let no = self.block(&mut other, ty, ind + 4);
                    cx.cost += other.cost.saturating_sub(cx.cost);
                    cx.multi = cx.multi.max(other.multi);
                    cx.rec = None;
                    return format!("if {cond} then\n{yes}\n{p}  else\n{no}");
                }
                2 => {
                    let (name, of) = self.scrutinee(cx, ind);
                    return self.matching(cx, ty, ind, name, &of);
                }
                3 => {
                    if let Some(text) = self.handle(cx, ty, ind) {
                        return text;
                    }
                }
                4 => {
                    if !self.cx_multi(cx, &cx.row) || cx.held == 0 {
                        let taken = std::mem::take(&mut cx.avail);
                        let body = self.framed(cx, cx.row.clone(), taken, ty, ind + 4);
                        let mut ok = cx.clone();
                        let x = self.name("x");
                        self.bind(&mut ok, x.clone(), ty.clone());
                        let yes = self.body(&mut ok, ty, ind + 4);
                        let m = self.name("x");
                        let mut err = cx.clone();
                        err.vars.push((m.clone(), Ty::Str));
                        let no = self.body(&mut err, ty, ind + 4);
                        cx.cost = ok.cost.max(err.cost);
                        cx.multi = ok.multi.max(err.multi);
                        return format!(
                            "match try_panic {body} with\n{p}  | Ok {x} ->{yes}\n{p}  | Err {m} ->{no}"
                        );
                    }
                }
                _ => {}
            }
        }
        self.expr(cx, ty, ind, 2)
    }

    /// rowが`row`で`avail`を持つフレームで、1回走る`(fn () -> ...)`。
    fn framed(
        &mut self,
        cx: &mut Cx,
        row: Row,
        avail: Vec<(String, Ty)>,
        ty: &Ty,
        ind: usize,
    ) -> String {
        let mut inner = Cx {
            avail,
            row,
            held: 0,
            ..cx.clone()
        };
        let body = self.block(&mut inner, ty, ind + 2);
        cx.cost = inner.cost;
        cx.multi = inner.multi;
        cx.rec = inner.rec;
        format!("(fn () ->\n{body})")
    }

    fn scrutinee(&mut self, cx: &mut Cx, ind: usize) -> (String, Ty) {
        let vars: Vec<(String, Ty)> = cx
            .vars
            .iter()
            .filter(|(_, t)| matches!(t, Ty::Tup(_) | Ty::Data(..) | Ty::Opt(_) | Ty::List(_)))
            .cloned()
            .collect();
        match self.c.weighted(&[
            2,
            if vars.is_empty() { 0 } else { 4 },
            if cx.avail.is_empty() { 0 } else { 4 },
            if cx.avail.len() < 2 { 0 } else { 6 },
        ]) {
            1 => self.c.pick(&vars).clone(),
            2 => {
                let at = self.c.below(cx.avail.len());
                cx.avail.remove(at)
            }
            3 => {
                self.shape("lin tuple match");
                Self::pair(cx)
            }
            _ => {
                let ty = self.local_ty(cx, 1);
                (self.expr(cx, &ty, ind, 2), ty)
            }
        }
    }

    /// この所の持つ2つの`Lin`の値を、1つにしたもの。
    fn pair(cx: &mut Cx) -> (String, Ty) {
        let (a, s) = cx.avail.pop().unwrap();
        let (b, t) = cx.avail.pop().unwrap();
        (format!("({a}, {b})"), Ty::Tup(vec![s, t]))
    }

    /// 型のコンストラクタと、そのフィールド。タプルは、名前が""のコンストラクタを1つ持つ。
    fn ctors_of(&self, ty: &Ty) -> Vec<(String, Vec<Ty>)> {
        match ty {
            Ty::Tup(ts) => vec![(String::new(), ts.clone())],
            Ty::Opt(t) => vec![
                ("None".into(), vec![]),
                ("Some".into(), vec![(**t).clone()]),
            ],
            Ty::Data(d, args) => {
                let sub = Subst {
                    vars: args.iter().cloned().map(Some).collect(),
                    tail: None,
                };
                let ctors = self.datas[*d].ctors.iter();
                ctors
                    .map(|(n, fs)| (n.clone(), fs.iter().map(|f| f.subst(&sub)).collect()))
                    .collect()
            }
            _ => vec![],
        }
    }

    /// `ty`のパターン。外れうるものは`refutable`のときだけ作る。変数は`cx`に束縛する。
    fn pattern(&mut self, cx: &mut Cx, ty: &Ty, refutable: bool, depth: usize) -> String {
        let lin = self.cx_lin(cx, ty);
        if depth > 0 && self.c.chance(65) {
            match ty {
                Ty::Int if refutable => return self.c.below(4).to_string(),
                Ty::Bool if refutable => return ["True", "False"][self.c.below(2)].into(),
                Ty::Str if refutable => return format!("\"s{}\"", self.c.below(3)),
                Ty::Unit => return "()".into(),
                Ty::List(t) if refutable => {
                    if self.c.chance(40) {
                        return "[]".into();
                    }
                    let head = self.pattern(cx, t, true, depth - 1);
                    let rest = self.pattern(cx, ty, true, depth - 1);
                    return format!("({head} :: {rest})");
                }
                Ty::Tup(_) | Ty::Data(..) | Ty::Opt(_) => {
                    let ctors = self.ctors_of(ty);
                    if refutable || ctors.len() == 1 {
                        let (name, fields) = self.c.pick(&ctors).clone();
                        let pats: Vec<String> = fields
                            .iter()
                            .map(|f| self.pattern(cx, f, refutable, depth - 1))
                            .collect();
                        let pat = ctor_text(&name, &pats);
                        if !lin && self.c.chance(15) {
                            let all = self.name("w");
                            cx.vars.push((all.clone(), ty.clone()));
                            return format!("({pat} as {all})");
                        }
                        return pat;
                    }
                }
                _ => {}
            }
        }
        if !lin && self.c.chance(25) {
            return "_".into();
        }
        let name = self.name("y");
        self.bind(cx, name.clone(), ty.clone());
        name
    }

    /// どの腕も`cx.avail`をすべて使い切る`match scrutinee with ...`。
    fn matching(&mut self, cx: &mut Cx, ty: &Ty, ind: usize, scrutinee: String, of: &Ty) -> String {
        let mut out = format!("match {scrutinee} with");
        let base = cx.clone();
        let mut arms: Vec<(String, Cx, bool)> = Vec::new();
        let structural = matches!(
            of,
            Ty::Int | Ty::Bool | Ty::Str | Ty::List(_) | Ty::Tup(_) | Ty::Data(..) | Ty::Opt(_)
        );
        if structural {
            for made in 0usize.. {
                if made >= 2 || !self.c.chance(60) {
                    break;
                }
                let mut arm = base.clone();
                let pat = self.pattern(&mut arm, of, true, 3);
                arms.push((pat, arm, true));
            }
        }
        let ctors = self.ctors_of(of);
        if ctors.len() > 1 && self.c.chance(70) {
            for (name, fields) in ctors {
                let mut arm = base.clone();
                let pats: Vec<String> = fields
                    .iter()
                    .map(|f| self.pattern(&mut arm, f, false, 2))
                    .collect();
                arms.push((ctor_text(&name, &pats), arm, false));
            }
        } else {
            let mut arm = base.clone();
            let pat = self.pattern(&mut arm, of, false, 2);
            arms.push((pat, arm, false));
        }
        let of_lin = self.cx_lin(cx, of);
        for (pat, mut arm, refutable) in arms {
            arm.cost = cx.cost;
            arm.multi = cx.multi;
            arm.rec = cx.rec;
            write!(out, "\n{}  | {pat}", pad(ind)).unwrap();
            if refutable && self.c.chance(20) {
                let mut guard = Cx {
                    avail: Vec::new(),
                    held: arm.held + arm.avail.len() + usize::from(of_lin),
                    rec: None,
                    ..arm.clone()
                };
                let cond = self.expr(&mut guard, &Ty::Bool, ind + 4, 1);
                arm.cost = guard.cost;
                arm.multi = guard.multi;
                write!(out, " when {cond}").unwrap();
            }
            let body = self.body(&mut arm, ty, ind + 6);
            cx.cost = arm.cost;
            cx.multi = arm.multi;
            write!(out, " ->{body}").unwrap();
        }
        cx.avail.clear();
        cx.rec = None;
        out
    }

    fn handle(&mut self, cx: &mut Cx, ty: &Ty, ind: usize) -> Option<String> {
        let outer_multi = self.cx_multi(cx, &cx.row);
        if outer_multi && cx.held > 0 {
            return None;
        }
        let p = pad(ind);
        // 届く関数のどれかが起こすエフェクトを扱うのが、ふつうの場合である
        let mut wanted: Vec<Label> = Vec::new();
        for sig in &self.sigs[..cx.upto] {
            wanted.extend(
                sig.row
                    .labels
                    .iter()
                    .filter(|l| !l.arg.as_ref().is_some_and(Ty::has_var))
                    .cloned(),
            );
        }
        for (_, ty) in &cx.vars {
            if let Ty::Fun(f) = ty {
                // 節は、操作の結果の型の値を作れなければならない
                let made = |l: &&Label| l.eff < VAR && Self::makeable(cx, l.arg.as_slice());
                wanted.extend(f.row.labels.iter().filter(made).cloned());
            }
        }
        let mut goal = cx.goal.take();
        let label = if let Some(label) = goal.as_mut().and_then(|g| g.1.pop()) {
            label
        } else if !wanted.is_empty() && self.c.chance(80) {
            self.c.pick(&wanted).clone()
        } else {
            let eff = self.c.below(self.effs.len());
            let vars = Self::vars_here(cx);
            let arg = self.effs[eff].param.then(|| self.ty(1, &vars, false, None));
            Label { eff, arg }
        };
        if cx.row.first(label.eff).is_some() {
            self.shape("same effect nested");
        }
        let mut row = cx.row.clone();
        row.push_front(label.clone());
        let state = if self.c.chance(45) {
            self.shape("state");
            let vars = Self::vars_here(cx);
            Some(self.ty(1, &vars, !outer_multi && cx.avail.is_empty(), None))
        } else {
            None
        };
        let state_lin = state.as_ref().is_some_and(|s| self.cx_lin(cx, s));
        let returns = state_lin || self.c.chance(55);
        let of = if returns {
            self.local_ty(cx, 1)
        } else {
            ty.clone()
        };
        let init = state.as_ref().map(|s| {
            let text = self.expr(cx, s, ind, 1);
            self.annotated(text, s)
        });
        cx.held += usize::from(state_lin);
        let taken = std::mem::take(&mut cx.avail);
        let body = if goal.is_some() {
            let mut inner = Cx {
                avail: taken,
                row,
                held: 0,
                goal,
                ..cx.clone()
            };
            let body = self.block(&mut inner, &of, ind + 6);
            cx.cost = inner.cost;
            cx.multi = inner.multi;
            cx.rec = inner.rec;
            format!("(fn () ->\n{body}) ()")
        } else if taken.is_empty() && self.c.chance(50) {
            let mut inner = Cx {
                avail: Vec::new(),
                row,
                held: 0,
                ..cx.clone()
            };
            let text = self.expr(&mut inner, &of, ind + 4, 3);
            cx.cost = inner.cost;
            cx.multi = inner.multi;
            cx.rec = inner.rec;
            if matches!(of, Ty::Fun(_)) {
                // 節は本体の後に来るので、型を書かないラムダには間に合わない
                self.annotated(text, &of)
            } else {
                text
            }
        } else {
            let text = self.framed(cx, row, taken, &of, ind + 4);
            format!("{text} ()")
        };
        cx.held -= usize::from(state_lin);
        let mut out = format!("handle {body}");
        if let Some(init) = init {
            write!(out, " from {init}").unwrap();
        }
        out += " with";
        let sub = Subst {
            vars: vec![label.arg.clone()],
            tail: None,
        };
        for op in self.effs[label.eff].ops.clone() {
            let (arg, res) = (op.arg.subst(&sub), op.res.subst(&sub));
            let mut inner = Cx {
                avail: Vec::new(),
                held: 0,
                rec: None,
                cost: 0,
                cap: CLOSURE,
                multi: 0,
                multi_cap: 1,
                goal: None,
                ..cx.clone()
            };
            let mut lines = Vec::new();
            let mut pat = self.param(&mut inner, &arg);
            if label.arg.is_some() && arg.printable() {
                // 本体は、エフェクトの引数を決めないことがある
                pat = format!("({pat} : {})", arg.show(&self.names));
            }
            let direct = op.many == Many::Once && self.c.chance(45);
            let word = if direct { "fn" } else { "ctl" };
            let mut head = format!("{word} {} {pat}", op.name);
            let k = self.name("k");
            if op.many == Many::Never {
                self.shape("never");
            } else if !direct {
                write!(head, " {k}").unwrap();
            }
            if let Some(state) = &state {
                let pat = self.param(&mut inner, state);
                write!(head, " {pat}").unwrap();
            }
            if cx.row.io && !cx.quiet && self.c.chance(70) {
                lines.push(format!("{p}      println \"{}\"", self.name("h")));
            }
            if cx.row.panic && self.c.chance(20) {
                // `optimize`が`perform`の所ごとに節を複製する大きさの上限を超える
                lines.push(format!(
                    "{p}      let {} = 1{}",
                    self.name("w"),
                    " + 1".repeat(45)
                ));
            }
            if direct {
                inner.held = 1;
                let of = match &state {
                    Some(state) => Ty::Tup(vec![res, state.clone()]),
                    None => res,
                };
                lines.push(self.block(&mut inner, &of, ind + 6));
            } else {
                if op.many != Many::Never {
                    let mut args = vec![res];
                    args.extend(state.clone());
                    let once = op.many == Many::Once;
                    let k_ty = Ty::Fun(Rc::new(Fun {
                        args,
                        row: cx.row.clone(),
                        ret: ty.clone(),
                        once,
                    }));
                    if once {
                        inner.avail.push((k, k_ty));
                    } else {
                        self.shape("multi");
                        inner.cap = CLOSURE * 4;
                        inner.multi_cap = 3;
                        inner.vars.push((k, k_ty));
                    }
                }
                lines.push(self.block(&mut inner, ty, ind + 6));
            }
            write!(out, "\n{p}  | {head} ->\n{}", lines.join("\n")).unwrap();
        }
        if returns {
            self.shape("return clause");
            let mut inner = Cx {
                avail: Vec::new(),
                held: 0,
                ..cx.clone()
            };
            let mut pat = self.param(&mut inner, &of);
            if let Some(state) = &state {
                let state = self.param(&mut inner, state);
                write!(pat, " {state}").unwrap();
            }
            let body = self.body(&mut inner, ty, ind + 6);
            cx.cost = inner.cost;
            cx.multi = inner.multi;
            cx.rec = inner.rec;
            write!(out, "\n{p}  | return {pat} ->{body}").unwrap();
        }
        Some(out)
    }

    // ---- 式 ----

    /// 型が`ty`の、分けられない式。型変数の値は`panic`にするしかないことがあるので、呼ぶ側は、rowが許す所でだけ頼む。
    fn expr(&mut self, cx: &mut Cx, ty: &Ty, ind: usize, depth: usize) -> String {
        assert!(
            cx.row.panic || !ty.holds_var(),
            "a type variable where `panic` is not allowed"
        );
        self.size -= 1;
        if depth == 0 || self.size < 0 {
            return self.leaf(cx, ty, ind);
        }
        let calls: Vec<usize> = (0..cx.upto)
            .filter(|&f| {
                let sig = &self.sigs[f];
                let mut sub = Subst {
                    vars: vec![None; sig.vars.len()],
                    tail: Some(cx.row.clone()),
                };
                unify(&sig.ret, ty, &mut sub)
            })
            .collect();
        let closures = cx
            .vars
            .iter()
            .any(|(_, t)| matches!(t, Ty::Fun(f) if f.ret == *ty));
        let own = match cx.rec {
            Some((f, left)) if left > 0 && self.sigs[f].ret == *ty => 8,
            _ => 0,
        };
        let int = *ty == Ty::Int && cx.row.panic;
        let choice = self.c.weighted(&[
            5,
            if calls.is_empty() { 0 } else { 5 },
            if closures { 9 } else { 0 },
            if cx.row.labels.is_empty() { 0 } else { 6 },
            if int { 5 } else { 0 },
            5,
            if matches!(ty, Ty::Bool | Ty::Str) {
                5
            } else {
                0
            },
            own,
            if ty.has_var() { 0 } else { 1 },
        ]);
        let made = match choice {
            1 => {
                let f = *self.c.pick(&calls);
                self.call(cx, f, Some(ty), ind, depth).map(|(text, _)| text)
            }
            2 => self.call_value(cx, ty, ind, depth),
            3 => self
                .perform(cx, Some(ty), ty, ind, depth)
                .map(|(text, _)| text),
            4 => {
                let a = self.expr(cx, ty, ind, depth - 1);
                let b = self.expr(cx, ty, ind, depth - 1);
                Some(match self.c.below(3) {
                    0 => format!("({a} + {b})"),
                    1 => format!("({a} - {b})"),
                    _ => format!("({a} * {b} % 97)"),
                })
            }
            5 => return self.build(cx, ty, ind, depth),
            6 => {
                let of = [Ty::Int, Ty::Str, Ty::Bool][self.c.below(3)].clone();
                let a = self.expr(cx, &of, ind, depth - 1);
                if *ty == Ty::Str {
                    Some(format!("(show {a})"))
                } else {
                    let b = self.expr(cx, &of, ind, depth - 1);
                    Some(format!("({a} {} {b})", ["==", "<", "!="][self.c.below(3)]))
                }
            }
            7 => {
                let (f, _) = cx.rec.unwrap();
                self.call(cx, f, Some(ty), ind, depth).map(|(text, _)| text)
            }
            8 => {
                let text = self.complex(cx, ty, ind + 2);
                Some(if text.starts_with('(') && !text.contains('\n') {
                    text
                } else {
                    format!("({text})")
                })
            }
            _ => None,
        };
        made.unwrap_or_else(|| self.leaf(cx, ty, ind))
    }

    /// いちばん小さい式。変数があれば変数、なければ定数。
    fn leaf(&mut self, cx: &mut Cx, ty: &Ty, ind: usize) -> String {
        let fits = |t: &Ty| {
            t == ty
                || matches!((t, ty), (Ty::Fun(a), Ty::Fun(b)) if b.once && !a.once && a.args.len() == 1
                    && Fun { once: true, ..(**a).clone() } == **b)
        };
        if self.cx_lin(cx, ty)
            && let Some(at) = cx.avail.iter().position(|(_, t)| fits(t))
        {
            return cx.avail.remove(at).0;
        }
        let vars: Vec<&(String, Ty)> = cx.vars.iter().filter(|(_, t)| fits(t)).collect();
        if !vars.is_empty() && self.c.chance(80) {
            return self.c.pick(&vars).0.clone();
        }
        let states: Vec<String> = cx
            .row
            .labels
            .iter()
            .filter(|l| l.eff >= VAR && self.vars[l.eff - VAR].1 == *ty)
            .map(|l| self.vars[l.eff - VAR].0.clone())
            .collect();
        if !states.is_empty() && self.c.chance(70) {
            return self.c.pick(&states).clone();
        }
        if let (Ty::Var(_), Some(v)) = (ty, vars.first()) {
            return v.0.clone();
        }
        self.build(cx, ty, ind, 0)
    }

    /// 型の導入の形。
    fn build(&mut self, cx: &mut Cx, ty: &Ty, ind: usize, depth: usize) -> String {
        let less = depth.saturating_sub(1);
        match ty {
            Ty::Int => self.c.below(10).to_string(),
            Ty::Bool => ["False", "True"][self.c.below(2)].into(),
            Ty::Str => format!("\"s{}\"", self.c.below(3)),
            Ty::Unit => "()".into(),
            Ty::List(t) => {
                let count = if depth == 0 { 0 } else { self.c.below(4) };
                let items = self.parts(cx, &vec![(**t).clone(); count], &[], ind, less);
                let text = format!("[{}]", items.join(", "));
                if count == 0 && ty.printable() {
                    format!("({text} : {})", ty.show(&self.names))
                } else {
                    text
                }
            }
            Ty::Opt(t) => {
                if depth > 0 && self.c.chance(70) {
                    format!("(Some {})", self.expr(cx, t, ind, less))
                } else if ty.printable() {
                    format!("(None : {})", ty.show(&self.names))
                } else {
                    "None".into()
                }
            }
            Ty::Tup(ts) => format!("({})", self.parts(cx, ts, &[], ind, less).join(", ")),
            Ty::Data(..) => {
                let ctors = self.ctors_of(ty);
                let (name, fields) = if depth == 0 {
                    ctors[0].clone()
                } else {
                    self.c.pick(&ctors).clone()
                };
                let parts = self.parts(cx, &fields, &[], ind, less);
                let text = ctor_text(&name, &parts);
                // このコンストラクタのどのフィールドにも現れない引数
                let open = matches!(ty, Ty::Data(id, args) if !args.is_empty()
                    && self.datas[*id].ctors.iter().any(|(n, fs)| *n == name && !fs.iter().any(Ty::has_var)));
                if (open || fields.len() < 2 && ty.has_var()) && ty.printable() {
                    format!("({text} : {})", ty.show(&self.names))
                } else {
                    text
                }
            }
            Ty::Fun(f) => self.function_value(cx, &f.clone(), ind, depth),
            Ty::Var(_) | Ty::Task(_) | Ty::Chan(_) => {
                if ty.printable() {
                    format!("(panic \"stuck\" : {})", ty.show(&self.names))
                } else {
                    "(panic \"stuck\")".into()
                }
            }
        }
    }

    /// 左から順に評価する式。どれも、後の式が走る間は持っておく。`known`は、検査器がすでに知っている型である。
    fn parts(
        &mut self,
        cx: &mut Cx,
        tys: &[Ty],
        known: &[Ty],
        ind: usize,
        depth: usize,
    ) -> Vec<String> {
        let held = cx.held;
        let mut out = Vec::new();
        for (at, ty) in tys.iter().enumerate() {
            self.checked = known
                .get(at)
                .is_some_and(|k| matches!(k, Ty::Fun(_)) && !k.has_var());
            out.push(self.expr(cx, ty, ind, depth));
            self.checked = false;
            cx.held += usize::from(self.cx_lin(cx, ty));
        }
        cx.held = held;
        out
    }

    fn function_value(&mut self, cx: &mut Cx, f: &Rc<Fun>, ind: usize, depth: usize) -> String {
        if depth > 0
            && self.c.chance(35)
            && let Some(text) = self.partial(cx, f, ind, depth)
        {
            return text;
        }
        let ctors: Vec<String> = self
            .ctors_of(&f.ret)
            .into_iter()
            .filter(|(name, fields)| !name.is_empty() && *fields == f.args && !f.once)
            .map(|(name, _)| name)
            .collect();
        if !ctors.is_empty() && self.c.chance(50) {
            return self.c.pick(&ctors).clone();
        }
        // イータ展開。このrowに収まるrowの関数の値
        let values: Vec<String> = cx
            .vars
            .iter()
            .filter(|(_, t)| {
                matches!(t, Ty::Fun(g) if g.args == f.args && g.ret == f.ret && g.row.within(&f.row).is_some()
                    && !(self.cx_multi(cx, &g.row) && f.args.iter().any(|a| self.cx_lin(cx, a))))
            })
            .map(|(n, _)| n.clone())
            .collect();
        if !values.is_empty() && self.c.chance(30) {
            let value = self.c.pick(&values).clone();
            let names: Vec<String> = f
                .args
                .iter()
                .map(|t| {
                    if *t == Ty::Unit {
                        "()".into()
                    } else {
                        self.name("x")
                    }
                })
                .collect();
            return format!("(fn {0} -> {value} {0})", names.join(" "));
        }
        let taken = if f.once {
            self.take_some(cx)
        } else {
            Vec::new()
        };
        let mut inner = Cx {
            avail: taken,
            row: f.row.clone(),
            held: 0,
            rec: None,
            cost: 0,
            cap: CLOSURE,
            multi: 0,
            multi_cap: 1,
            goal: None,
            ..cx.clone()
        };
        let checked = std::mem::take(&mut self.checked);
        let mut pats: Vec<String> = Vec::new();
        for ty in &f.args {
            pats.push(self.lambda_param(&mut inner, ty, checked));
        }
        // `A -> <row> B -> <row2> ret`を1つのラムダにする。1つ目の矢印の結果は部分適用である
        let mut ret = f.ret.clone();
        if let Ty::Fun(g) = &f.ret
            && inner.avail.is_empty()
            && !g.once
            && self.c.chance(50)
        {
            for ty in &g.args {
                pats.push(self.lambda_param(&mut inner, ty, checked));
            }
            inner.row = g.row.clone();
            ret = g.ret.clone();
        }
        self.eager = self.c.chance(60);
        let body = self.body(&mut inner, &ret, ind + 4);
        self.eager = false;
        format!("(fn {} ->{body})", pats.join(" "))
    }

    /// ラムダの引数。ラムダの型が分かっていなければ (`checked`が偽)、型を書く。本体が型を決めるとは限らない。
    fn lambda_param(&mut self, cx: &mut Cx, ty: &Ty, checked: bool) -> String {
        let pat = self.param(cx, ty);
        if ty.printable() && !matches!(ty, Ty::Unit) && (!checked || self.c.chance(20)) {
            format!("({pat} : {})", ty.show(&self.names))
        } else {
            pat
        }
    }

    /// トップレベルの関数に引数の一部を渡した、型が`f`の値。
    fn partial(&mut self, cx: &mut Cx, f: &Fun, ind: usize, depth: usize) -> Option<String> {
        let found: Vec<usize> = (0..cx.upto)
            .filter(|&s| {
                let sig = &self.sigs[s];
                sig.params.len() >= f.args.len()
                    && !(sig.fuel.is_some() && sig.params.len() == f.args.len())
                    // `Lin`の型で自分を呼ぶので、閉包はどれも`once`である
                    && !sig.lin_rec
                    && sig.cost <= CLOSURE
                    && sig.multi <= 1
                    && !(cx.quiet && sig.row.io)
            })
            .collect();
        for _ in 0..3.min(found.len()) {
            let s = *self.c.pick(&found);
            let sig = self.sigs[s].clone();
            let split = sig.params.len() - f.args.len();
            let mut sub = Subst {
                vars: vec![None; sig.vars.len()],
                tail: None,
            };
            if !self.instantiate_row(&sig, &f.row, &mut sub, None) {
                continue;
            }
            if !sig.params[split..]
                .iter()
                .zip(&f.args)
                .all(|(p, a)| unify(p, a, &mut sub))
                || !unify(&sig.ret, &f.ret, &mut sub)
                || !self.fill(cx, &sig, &mut sub)
            {
                continue;
            }
            let given: Vec<Ty> = sig.params[..split].iter().map(|p| p.subst(&sub)).collect();
            if !Self::makeable(cx, &given) || !f.once && given.iter().any(|g| self.cx_lin(cx, g)) {
                continue;
            }
            self.shape("partial application");
            let args = self.arguments(cx, &sig, &given, ind, depth);
            return Some(if args.is_empty() {
                sig.name
            } else {
                format!("({} {})", sig.name, args.join(" "))
            });
        }
        None
    }

    fn arguments(
        &mut self,
        cx: &mut Cx,
        sig: &Sig,
        tys: &[Ty],
        ind: usize,
        depth: usize,
    ) -> Vec<String> {
        let mut args = Vec::new();
        let mut tys = tys;
        let mut known = &sig.params[..tys.len()];
        if let (Some(fuel), Some((_, rest))) = (sig.fuel, tys.split_first()) {
            args.push(self.c.below(fuel + 1).to_string());
            tys = rest;
            known = &known[1..];
        }
        args.extend(self.parts(cx, tys, known, ind, depth.saturating_sub(1)));
        args
    }

    /// シグネチャのラベルを`row`と組にし、残りをrowの変数に入れる。
    fn instantiate_row(
        &mut self,
        sig: &Sig,
        row: &Row,
        sub: &mut Subst,
        tail: Option<Row>,
    ) -> bool {
        if sig.row.io && !row.io || sig.row.panic && !row.panic {
            return false;
        }
        let mut rest = row.labels.clone();
        for label in &sig.row.labels {
            let Some(at) = rest.iter().position(|l| l.eff == label.eff) else {
                return false;
            };
            let found = rest.remove(at);
            if let (Some(a), Some(b)) = (&label.arg, &found.arg)
                && !unify(a, b, sub)
            {
                return false;
            }
        }
        if !sig.row.tail {
            return true;
        }
        let rest = Row {
            labels: rest,
            ..row.clone()
        };
        let mut tail = match tail {
            Some(tail) => {
                // 引数の持ち込むものは、残ったものに収まらなければならない
                if tail.within(&rest).is_none() {
                    return false;
                }
                tail
            }
            None => rest,
        };
        // シグネチャがrowの変数の隣に書くラベルは、変数の中には重ねて入れない
        tail.io &= !sig.row.io;
        tail.panic &= !sig.row.panic;
        tail.asy &= !sig.row.asy;
        sub.tail = Some(tail);
        true
    }

    /// まだ決まっていない型変数を選び、Kindを確かめる。
    fn fill(&mut self, cx: &Cx, sig: &Sig, sub: &mut Subst) -> bool {
        for (var, &lin) in sig.vars.iter().enumerate() {
            let ty = match &sub.vars[var] {
                Some(ty) => ty.clone(),
                None => {
                    let vars = Self::vars_here(cx);
                    let ty = self.ty(1, &vars, lin, None);
                    sub.vars[var] = Some(ty.clone());
                    ty
                }
            };
            if !lin && self.cx_lin(cx, &ty) {
                return false;
            }
        }
        match &sub.tail {
            Some(tail) => sig.tail_multi || !self.cx_multi(cx, tail),
            None => true,
        }
    }

    fn call(
        &mut self,
        cx: &mut Cx,
        f: usize,
        want: Option<&Ty>,
        ind: usize,
        depth: usize,
    ) -> Option<(String, Ty)> {
        let sig = self.sigs[f].clone();
        let own = matches!(cx.rec, Some((g, _)) if g == f);
        if !own && (cx.cost + sig.cost > cx.cap || cx.multi + sig.multi > cx.multi_cap)
            || cx.quiet && sig.row.io
        {
            return None;
        }
        let growing = own && sig.params.iter().any(|ty| matches!(ty, Ty::Fun(_)));
        if growing && self.growing == GROWING {
            return None;
        }
        let mut sub = Subst {
            vars: vec![None; sig.vars.len()],
            tail: None,
        };
        // rowの変数は、手元の関数の値から取るか、残ったものすべてにする
        let mut tail = None;
        if sig.row.tail && self.c.chance(50) {
            let mut tails = Vec::new();
            for param in &sig.params {
                if let Ty::Fun(p) = param
                    && p.row.tail
                {
                    for (_, ty) in &cx.vars {
                        if let Ty::Fun(g) = ty
                            && g.args.len() == p.args.len()
                            // rowの変数の隣の`IO`と`Panic`には、解が2つある
                            && (p.row.panic || !g.row.panic)
                            && (p.row.io || !g.row.io)
                            && let Some(rest) = (Row {
                                tail: false,
                                ..p.row.clone()
                            })
                            .within(&g.row)
                        {
                            tails.push(Row {
                                labels: rest,
                                ..g.row.clone()
                            });
                        }
                    }
                }
            }
            if !tails.is_empty() {
                tail = Some(self.c.pick(&tails).clone());
            }
        }
        if !self.instantiate_row(&sig, &cx.row.clone(), &mut sub, tail) {
            return None;
        }
        let grows = own && want.is_none() && !sig.vars.is_empty() && self.c.chance(70);
        if grows {
            // 再帰の呼び出しの型が育つ
            for (var, bound) in sub.vars.iter_mut().enumerate() {
                if bound.is_none() {
                    let this = Ty::Var(var);
                    *bound = Some(match self.c.below(3) {
                        0 => Ty::Opt(Rc::new(this)),
                        1 => Ty::Tup(vec![this, Ty::Int]),
                        _ => Ty::List(Rc::new(this)),
                    });
                }
            }
        }
        if let Some(want) = want
            && !unify(&sig.ret, want, &mut sub)
        {
            return None;
        }
        if !self.fill(cx, &sig, &mut sub) {
            return None;
        }
        let row = sig.row.subst(&sub);
        if self.cx_multi(cx, &row) && !Self::free(cx) {
            return None;
        }
        let params: Vec<Ty> = sig.params.iter().map(|p| p.subst(&sub)).collect();
        if !Self::makeable(cx, &params) {
            return None;
        }
        if sig.row.tail && !sig.row.labels.is_empty()
            || row.within(&cx.row).is_some_and(|r| !r.is_empty()) && row.tail
        {
            self.shape("mask");
        }
        if grows {
            self.shape("polymorphic recursion");
        }
        // 引数もほかの呼び出しを持ちうるので、その前に引く
        self.growing += u32::from(growing);
        if own {
            let lin = sub.vars.iter().flatten().any(|ty| self.cx_lin(cx, ty));
            self.sigs[f].lin_rec |= lin;
            let (_, left) = cx.rec.as_mut().unwrap();
            *left -= 1;
        } else {
            cx.cost += sig.cost;
            cx.multi += sig.multi;
        }
        let mut args = self.arguments(cx, &sig, &params, ind, depth);
        if own {
            args[0] = format!("({} - 1)", cx.vars[0].0);
        }
        let ret = sig.ret.subst(&sub);
        Some((format!("({} {})", sig.name, args.join(" ")), ret))
    }

    /// その型の値をここに書けるか。型変数の値は`panic`にするしかないことがある。
    fn makeable(cx: &Cx, tys: &[Ty]) -> bool {
        cx.row.panic || !tys.iter().any(Ty::has_var)
    }

    /// ブロックにある関数の値を呼ぶ。
    fn call_value(&mut self, cx: &mut Cx, ty: &Ty, ind: usize, depth: usize) -> Option<String> {
        let found: Vec<(String, Rc<Fun>)> = cx
            .vars
            .iter()
            .filter_map(|(n, t)| match t {
                Ty::Fun(f)
                    if f.ret == *ty
                        && f.row.within(&cx.row).is_some()
                        && Self::makeable(cx, &f.args) =>
                {
                    Some((n.clone(), f.clone()))
                }
                _ => None,
            })
            .collect();
        if found.is_empty() {
            return None;
        }
        let (name, f) = self.c.pick(&found).clone();
        if !self.affordable(cx, &f.row) {
            return None;
        }
        if f.row.tail && f.row.within(&cx.row).is_some_and(|rest| !rest.is_empty()) {
            self.shape("mask");
        }
        let args = self.parts(cx, &f.args, &[], ind, depth - 1);
        Some(format!("({name} {})", args.join(" ")))
    }

    /// 結果の型が`want`の操作か、どれかの操作を起こす。`any`は、`never`の操作の取る型である。
    fn perform(
        &mut self,
        cx: &mut Cx,
        want: Option<&Ty>,
        any: &Ty,
        ind: usize,
        depth: usize,
    ) -> Option<(String, Ty)> {
        let mut found = Vec::new();
        let mut seen = usize::MAX;
        for label in &cx.row.labels {
            if label.eff == seen || label.eff >= VAR {
                continue;
            }
            seen = label.eff;
            let typed = label.arg.is_some();
            let sub = Subst {
                vars: vec![label.arg.clone()],
                tail: None,
            };
            for op in &self.effs[label.eff].ops {
                let res = if op.many == Many::Never {
                    any.clone()
                } else {
                    op.res.subst(&sub)
                };
                let op = Op {
                    arg: op.arg.subst(&sub),
                    ..op.clone()
                };
                if want.is_some_and(|want| *want != res)
                    || !Self::makeable(cx, std::slice::from_ref(&op.arg))
                    || op.many == Many::Never && !res.printable()
                    || typed && !op.arg.printable()
                {
                    continue;
                }
                // `never`はプログラムの道を終わらせるので、まれにする
                for _ in 0..if op.many == Many::Never { 1 } else { 4 } {
                    found.push((op.clone(), res.clone(), typed));
                }
            }
        }
        if found.is_empty() || cx.cost + CLOSURE > cx.cap {
            return None;
        }
        let (op, res, typed) = self.c.pick(&found).clone();
        let multi = u32::from(op.many == Many::Multi);
        if multi == 1 && !Self::free(cx) || cx.multi + multi > cx.multi_cap {
            return None;
        }
        cx.cost += CLOSURE;
        cx.multi += multi;
        let mut arg = self.expr(cx, &op.arg, ind, depth.saturating_sub(1));
        if typed && op.arg.any(&mut |t| matches!(t, Ty::Fun(_))) {
            // エフェクトの引数は、ラムダのrowをそのまま取る
            arg = format!("({arg} : {})", op.arg.show(&self.names));
        }
        let text = if (op.many == Many::Never || typed) && res.printable() {
            // 戻らない呼び出しの型を決めるものはほかになく、エフェクトの引数を決めるものもないことがある
            format!("({} {arg} : {})", op.name, res.show(&self.names))
        } else {
            format!("({} {arg})", op.name)
        };
        Some((text, res))
    }
}

fn ctor_text(name: &str, parts: &[String]) -> String {
    match (name.is_empty(), parts.is_empty()) {
        (true, _) => format!("({})", parts.join(", ")),
        (false, true) => name.to_string(),
        (false, false) => format!("({name} {})", parts.join(" ")),
    }
}
