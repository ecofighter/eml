//! 生成するプログラムの型とrow。

use std::fmt::Write;
use std::rc::Rc;

/// この番号から後のエフェクトは、変数`var`のエフェクトである。書ける名前を持たない。
pub const VAR: usize = 1000;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ty {
    Int,
    Bool,
    Str,
    Unit,
    List(Rc<Ty>),
    Opt(Rc<Ty>),
    Tup(Vec<Ty>),
    Data(usize, Vec<Ty>),
    Fun(Rc<Fun>),
    Var(usize),
    Task(Rc<Ty>),
    Chan(Rc<Ty>),
}

/// `once A -> once B -> <row> ret`。rowが起きるのは、すべての引数を受けた後である。
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Fun {
    pub args: Vec<Ty>,
    pub row: Row,
    pub ret: Ty,
    pub once: bool,
}

/// ラベルはエフェクトで安定に並べる。同じエフェクトのラベルは、内側を先にした順のままである。
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Row {
    pub labels: Vec<Label>,
    pub io: bool,
    pub panic: bool,
    pub asy: bool,
    pub tail: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Label {
    pub eff: usize,
    pub arg: Option<Ty>,
}

impl Row {
    pub fn push_front(&mut self, label: Label) {
        let at = self.labels.partition_point(|l| l.eff < label.eff);
        self.labels.insert(at, label);
    }

    pub fn first(&self, eff: usize) -> Option<&Label> {
        self.labels.iter().find(|l| l.eff == eff)
    }

    pub fn sort(&mut self) {
        self.labels.sort_by_key(|l| l.eff);
    }

    /// 今のrowが`outer`の所で、このrowの関数を呼べるか。呼べれば、`outer`のラベルのうち末尾の前に残るものを返す。
    pub fn within(&self, outer: &Row) -> Option<Vec<Label>> {
        if self.io && !outer.io || self.panic && !outer.panic || self.asy && !outer.asy {
            return None;
        }
        if self.tail && !outer.tail {
            return None;
        }
        let mut rest = outer.labels.clone();
        for label in &self.labels {
            let at = rest.iter().position(|l| l.eff == label.eff)?;
            if rest[at].arg != label.arg {
                return None;
            }
            rest.remove(at);
        }
        Some(rest)
    }

    pub fn show(&self, names: &Names) -> String {
        let mut parts: Vec<String> = self
            .labels
            .iter()
            .map(|l| match &l.arg {
                None => names.effs[l.eff].clone(),
                Some(arg) => format!("{} {}", names.effs[l.eff], arg.atom(names)),
            })
            .collect();
        for (on, name) in [(self.io, "IO"), (self.panic, "Panic"), (self.asy, "Async")] {
            if on {
                parts.push(name.to_string());
            }
        }
        match (parts.is_empty(), self.tail) {
            (true, false) => String::new(),
            (true, true) => "<e> ".to_string(),
            (false, false) => format!("<{}> ", parts.join(", ")),
            (false, true) => format!("<{} | e> ", parts.join(", ")),
        }
    }
}

#[derive(Default)]
pub struct Names {
    pub effs: Vec<String>,
    pub datas: Vec<String>,
}

pub const TYVARS: [&str; 3] = ["a", "b", "c"];

impl Ty {
    pub fn show(&self, names: &Names) -> String {
        match self {
            Ty::Int => "Int".into(),
            Ty::Bool => "Bool".into(),
            Ty::Str => "String".into(),
            Ty::Unit => "Unit".into(),
            Ty::List(t) => format!("List {}", t.atom(names)),
            Ty::Opt(t) => format!("Option {}", t.atom(names)),
            Ty::Task(t) => format!("Async.Task {}", t.atom(names)),
            Ty::Chan(t) => format!("Chan.Chan {}", t.atom(names)),
            Ty::Tup(ts) => {
                let ts: Vec<String> = ts.iter().map(|t| t.show(names)).collect();
                format!("({})", ts.join(", "))
            }
            Ty::Data(d, args) => {
                let mut out = names.datas[*d].clone();
                for arg in args {
                    write!(out, " {}", arg.atom(names)).unwrap();
                }
                out
            }
            Ty::Var(v) => TYVARS[*v].into(),
            Ty::Fun(f) => f.show(names),
        }
    }

    pub fn atom(&self, names: &Names) -> String {
        let text = self.show(names);
        match self {
            Ty::List(_) | Ty::Opt(_) | Ty::Fun(_) | Ty::Task(_) | Ty::Chan(_) => {
                format!("({text})")
            }
            Ty::Data(_, args) if !args.is_empty() => format!("({text})"),
            _ => text,
        }
    }

    pub fn any(&self, f: &mut impl FnMut(&Ty) -> bool) -> bool {
        if f(self) {
            return true;
        }
        match self {
            Ty::List(t) | Ty::Opt(t) | Ty::Task(t) | Ty::Chan(t) => t.any(f),
            Ty::Tup(ts) | Ty::Data(_, ts) => ts.iter().any(|t| t.any(f)),
            Ty::Fun(fun) => {
                fun.args.iter().any(|t| t.any(f))
                    || fun.ret.any(f)
                    || fun
                        .row
                        .labels
                        .iter()
                        .any(|l| l.arg.as_ref().is_some_and(|a| a.any(f)))
            }
            _ => false,
        }
    }

    pub fn has_var(&self) -> bool {
        self.any(&mut |t| matches!(t, Ty::Var(_)))
    }

    /// 値を作るのに、型変数の値が要るか。関数の値は、それを自分のrowの中で作る。
    pub fn holds_var(&self) -> bool {
        match self {
            Ty::Fun(_) => false,
            Ty::List(t) | Ty::Opt(t) => t.holds_var(),
            Ty::Tup(ts) | Ty::Data(_, ts) => ts.iter().any(Ty::holds_var),
            _ => self.has_var(),
        }
    }

    /// 型を書けるか。`var`のエフェクトには名前がない。
    pub fn printable(&self) -> bool {
        !self.any(&mut |t| matches!(t, Ty::Fun(f) if f.row.labels.iter().any(|l| l.eff >= VAR)))
    }

    pub fn subst(&self, sub: &Subst) -> Ty {
        match self {
            Ty::Var(v) => sub
                .vars
                .get(*v)
                .cloned()
                .flatten()
                .unwrap_or_else(|| self.clone()),
            Ty::List(t) => Ty::List(Rc::new(t.subst(sub))),
            Ty::Opt(t) => Ty::Opt(Rc::new(t.subst(sub))),
            Ty::Task(t) => Ty::Task(Rc::new(t.subst(sub))),
            Ty::Chan(t) => Ty::Chan(Rc::new(t.subst(sub))),
            Ty::Tup(ts) => Ty::Tup(ts.iter().map(|t| t.subst(sub)).collect()),
            Ty::Data(d, ts) => Ty::Data(*d, ts.iter().map(|t| t.subst(sub)).collect()),
            Ty::Fun(f) => Ty::Fun(Rc::new(Fun {
                args: f.args.iter().map(|t| t.subst(sub)).collect(),
                row: f.row.subst(sub),
                ret: f.ret.subst(sub),
                once: f.once,
            })),
            _ => self.clone(),
        }
    }
}

impl Fun {
    pub fn show(&self, names: &Names) -> String {
        let mut out = String::new();
        for (index, arg) in self.args.iter().enumerate() {
            // 閉包が持つものは、その部分適用も持つ
            if self.once {
                out.push_str("once ");
            }
            let last = index + 1 == self.args.len();
            let row = if last {
                self.row.show(names)
            } else {
                String::new()
            };
            write!(out, "{} -> {row}", arg.atom(names)).unwrap();
        }
        out + &self.ret.atom(names)
    }
}

/// シグネチャの具体化。型変数とrowの変数の中身である。
#[derive(Clone, Default)]
pub struct Subst {
    pub vars: Vec<Option<Ty>>,
    pub tail: Option<Row>,
}

impl Row {
    pub fn subst(&self, sub: &Subst) -> Row {
        let mut row = self.clone();
        for label in &mut row.labels {
            label.arg = label.arg.as_ref().map(|a| a.subst(sub));
        }
        if let (true, Some(tail)) = (self.tail, &sub.tail) {
            row.labels.extend(tail.labels.iter().cloned());
            row.sort();
            row.io |= tail.io;
            row.panic |= tail.panic;
            row.asy |= tail.asy;
            row.tail = tail.tail;
        }
        row
    }
}

/// シグネチャの型を、欲しい型と照らす。rowは、`sub.tail`が決まってから比べる。
pub fn unify(pattern: &Ty, ty: &Ty, sub: &mut Subst) -> bool {
    match (pattern, ty) {
        (Ty::Var(v), _) => match &sub.vars[*v] {
            Some(bound) => bound == ty,
            None => {
                sub.vars[*v] = Some(ty.clone());
                true
            }
        },
        (Ty::List(a), Ty::List(b))
        | (Ty::Opt(a), Ty::Opt(b))
        | (Ty::Task(a), Ty::Task(b))
        | (Ty::Chan(a), Ty::Chan(b)) => unify(a, b, sub),
        (Ty::Tup(a), Ty::Tup(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| unify(a, b, sub))
        }
        (Ty::Data(d, a), Ty::Data(e, b)) => {
            d == e && a.iter().zip(b).all(|(a, b)| unify(a, b, sub))
        }
        (Ty::Fun(a), Ty::Fun(b)) => {
            a.once == b.once
                && a.args.len() == b.args.len()
                && a.args.iter().zip(&b.args).all(|(a, b)| unify(a, b, sub))
                && unify(&a.ret, &b.ret, sub)
                && a.row.subst(sub) == b.row
        }
        _ => pattern == ty,
    }
}
