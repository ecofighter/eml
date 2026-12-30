//! エフェクトを扱う関数で、外側の同じエフェクトを起こす関数の値を包んだもの。操作、handler、関数の値のどれもが、出力
//! する1つの数に行き着くので、違うhandlerに届いた呼び出しは出力に現れる。

use std::fmt::Write;

use crate::choice::Choices;
use crate::generate::Function;

#[derive(Clone, Copy, PartialEq)]
enum T {
    Int,
    Str,
    Bool,
    Pair,
    List,
}

impl T {
    fn name(self) -> &'static str {
        match self {
            T::Int => "Int",
            T::Str => "String",
            T::Bool => "Bool",
            T::Pair => "(Int, String)",
            T::List => "(List Int)",
        }
    }

    fn value(self, n: &str) -> String {
        match self {
            T::Int => format!("({n})"),
            T::Str => format!("(if ({n}) % 2 == 0 then \"aa\" else \"b\")"),
            T::Bool => format!("(({n}) % 3 == 0)"),
            T::Pair => format!("({n}, \"z\")"),
            T::List => format!("[{n}, 1]"),
        }
    }

    fn number(self, v: &str) -> String {
        match self {
            T::Int => v.to_string(),
            T::Str => format!("(if {v} == \"aa\" then 2 else 3)"),
            T::Bool => format!("(if {v} then 5 else 4)"),
            T::Pair => format!("(pairNumber {v})"),
            T::List => format!("(listNumber {v})"),
        }
    }
}

const PAIR: &str = "pairNumber : (Int, String) -> <Panic> Int
pairNumber (a, s) = if s == \"z\" then a + 1 else a

";

const LIST: &str = "listNumber : List Int -> <Panic> Int
listNumber xs = match xs with
  | [] -> 0
  | x :: rest -> (x * 3 + listNumber rest) % 10007

";

struct Effect {
    multi: bool,
    /// `take : a -> Int`
    take: bool,
    /// `never quit : a -> z`
    quit: bool,
}

#[derive(Clone)]
struct Layer {
    name: String,
    eff: usize,
    ty: T,
    /// エフェクトを、扱わずに起こす。
    open: bool,
    /// 関数の値も同じエフェクトを起こし、この関数のhandlerに届く。
    own: bool,
}

#[derive(Clone)]
struct Cx {
    /// エフェクトごとに、周りのhandlerが返すもの。いちばん内側が最後である。
    seen: [Vec<T>; 2],
    /// 関数の値と、rowの変数のほかに起こすエフェクトとその型。
    callback: Option<(String, Option<(usize, T)>)>,
    /// 再帰する関数の、数え下ろす変数の名前。
    fuel: Option<(String, Layer)>,
    upto: usize,
    /// ここに置いてよい、関数の呼び出しと入れ子のhandlerの残りの数。
    calls: usize,
}

struct Gen<'a> {
    c: &'a mut Choices,
    effs: Vec<Effect>,
    layers: Vec<Layer>,
    fresh: usize,
}

/// エフェクト、関数、`main`のはじめに置く行。
pub fn layers(c: &mut Choices) -> (String, Vec<Function>, String) {
    let mut g = Gen {
        c,
        effs: Vec::new(),
        layers: Vec::new(),
        fresh: 0,
    };
    let mut out = String::new();
    for eff in 0..2 {
        let effect = Effect {
            multi: g.c.chance(20),
            take: g.c.chance(40),
            quit: g.c.chance(40),
        };
        writeln!(out, "effect L{eff} a where").unwrap();
        writeln!(
            out,
            "  {}ask{eff} : Int -> a",
            if effect.multi { "multi " } else { "" }
        )
        .unwrap();
        if effect.take {
            writeln!(out, "  take{eff} : a -> Int").unwrap();
        }
        if effect.quit {
            writeln!(out, "  never quit{eff} : a -> z").unwrap();
        }
        out.push('\n');
        g.effs.push(effect);
    }
    let function = |name: &str, text| Function {
        name: name.into(),
        text,
        shapes: ["layers"].into(),
    };
    let mut functions = vec![
        function("pairNumber", PAIR.into()),
        function("listNumber", LIST.into()),
    ];
    for _ in 0..1 + g.c.below(3) {
        let text = g.layer();
        functions.push(function(&g.layers.last().unwrap().name, text));
    }
    let mut main = String::new();
    for _ in 0..1 + g.c.below(2) {
        g.main(&mut main);
    }
    (out, functions, main)
}

impl Gen<'_> {
    fn name(&mut self, prefix: &str) -> String {
        self.fresh += 1;
        format!("{prefix}{}", self.fresh)
    }

    fn ty(&mut self) -> T {
        [T::Int, T::Int, T::Str, T::Bool, T::Pair, T::List][self.c.below(6)]
    }

    fn layer(&mut self) -> String {
        let (eff, ty) = (self.c.below(2), self.ty());
        let layer = Layer {
            name: self.name("layer"),
            eff,
            ty,
            open: self.c.chance(35),
            own: self.c.chance(30),
        };
        let label = format!("L{eff} {}, ", ty.name());
        let mut out = format!(
            "{} : Int -> (Int -> <{}Panic | e> Int) -> <{}Panic | e> Int\n{} n f =\n",
            layer.name,
            if layer.own { &label } else { "" },
            if layer.open { &label } else { "" },
            layer.name
        );
        let multi = self.effs.iter().any(|e| e.multi);
        let recursive = !multi && self.c.chance(45);
        let mut cx = Cx {
            seen: [Vec::new(), Vec::new()],
            callback: Some(("f".into(), layer.own.then_some((eff, ty)))),
            fuel: recursive.then(|| ("n".into(), layer.clone())),
            upto: self.layers.len(),
            calls: 1,
        };
        let stop = if layer.own { "n + 7" } else { "f 7" };
        writeln!(out, "  if n <= 0 then {stop}\n  else").unwrap();
        if layer.open {
            cx.seen[eff].push(ty);
            self.body(&mut cx, 4, "n", &mut out);
        } else {
            self.handle(&mut cx, (eff, ty), 0, 4, "n", &mut out);
        }
        out.push('\n');
        self.layers.push(layer);
        out
    }

    /// 値が数であるブロックの行。
    fn body(&mut self, cx: &mut Cx, ind: usize, start: &str, out: &mut String) {
        let pad = " ".repeat(ind);
        let mut acc = start.to_string();
        for _ in 0..2 + self.c.below(3) {
            let next = self.name("r");
            let Some(value) = self.item(cx, ind, &acc) else {
                continue;
            };
            let v = self.name("v");
            writeln!(out, "{pad}let {v} = {value}").unwrap();
            writeln!(out, "{pad}let {next} = ({acc} * 31 + {v}) % 10007").unwrap();
            acc = next;
        }
        writeln!(out, "{pad}{acc}").unwrap();
    }

    fn item(&mut self, cx: &mut Cx, ind: usize, acc: &str) -> Option<String> {
        match self.c.weighted(&[5, 5, 6, 3]) {
            0 => self.perform(cx, acc),
            1 => self.callback(cx, &format!("({acc} % 100)")),
            2 => self.call(cx, acc, ind),
            _ => {
                if cx.calls == 0 {
                    return None;
                }
                cx.calls -= 1;
                let mut out = String::new();
                let mut inner = cx.clone();
                let label = (self.c.below(2), self.ty());
                self.handle(&mut inner, label, 0, ind + 4, acc, &mut out);
                Some(format!("\n{}", out.trim_end()))
            }
        }
    }

    fn perform(&mut self, cx: &Cx, n: &str) -> Option<String> {
        let eff = self.c.below(2);
        let eff = if !cx.seen[eff].is_empty() {
            eff
        } else {
            1 - eff
        };
        let ty = *cx.seen[eff].last()?;
        let effect = &self.effs[eff];
        let k = self.c.below(20);
        if effect.quit && self.c.chance(20) {
            return Some(format!(
                "if {n} % 7 == {} then (quit{eff} {} : Int) else {k}",
                k % 7,
                ty.value(&format!("{n} + {k}"))
            ));
        }
        if effect.take && self.c.chance(35) {
            return Some(format!("take{eff} {}", ty.value(&format!("{n} + {k}"))));
        }
        Some(ty.number(&format!("(ask{eff} ({n} + {k}) : {})", ty.name())))
    }

    /// 関数の値の呼び出し。その起こす操作に、ここのhandlerが答えられるときだけ作る。
    fn callback(&mut self, cx: &Cx, n: &str) -> Option<String> {
        let (name, own) = cx.callback.clone()?;
        if own.is_some_and(|(eff, ty)| cx.seen[eff].last() != Some(&ty)) {
            return None;
        }
        Some(format!("{name} {n}"))
    }

    fn call(&mut self, cx: &mut Cx, n: &str, ind: usize) -> Option<String> {
        if cx.calls == 0 {
            return None;
        }
        let mut found: Vec<(Layer, String)> = Vec::new();
        for layer in &self.layers[..cx.upto] {
            found.push((layer.clone(), (1 + self.c.below(2)).to_string()));
        }
        if let Some((fuel, layer)) = &cx.fuel {
            for _ in 0..3 {
                found.push((layer.clone(), format!("({fuel} - 1)")));
            }
        }
        found.retain(|(l, _)| !l.open || cx.seen[l.eff].last() == Some(&l.ty));
        if found.is_empty() {
            return None;
        }
        cx.calls -= 1;
        let (layer, count) = self.c.pick(&found).clone();
        let same = |own: Option<(usize, T)>| own == layer.own.then_some((layer.eff, layer.ty));
        if let Some((f, own)) = &cx.callback
            && same(*own)
            && self.c.chance(40)
        {
            return Some(format!("{} {count} {f}", layer.name));
        }
        // 関数の値は、関数のrowが残すものと、自分のrowが名指すラベルを起こす
        let mut inner = cx.clone();
        if layer.open {
            inner.seen[layer.eff].pop();
        }
        if layer.own {
            inner.seen[layer.eff].push(layer.ty);
        }
        let one = |g: &mut Self| {
            let x = g.name("x");
            let mut terms = vec![format!("{x} * 3 + {}", g.c.below(9))];
            for _ in 0..1 + g.c.below(2) {
                terms.extend(match g.c.below(3) {
                    0 => g.callback(&inner, &x),
                    _ => g.perform(&inner, &x).map(|t| format!("({t})")),
                });
            }
            format!("fn {x} -> ({} + {n}) % 10007", terms.join(" + "))
        };
        if self.c.chance(50) {
            return Some(format!("{} {count} ({})", layer.name, one(self)));
        }
        // どの関数かは、特殊化には分からない
        let pad = " ".repeat(ind + 4);
        let g = self.name("g");
        let (a, b) = (one(self), one(self));
        Some(format!(
            "match [{a}, {b}] with\n{pad}| _ :: {g} :: _ -> {} {count} {g}\n{pad}| _ -> 0",
            layer.name
        ))
    }

    /// 1つのエフェクトのhandlerでブロックを包む。間に、あと`nest`個のhandlerを入れる。
    fn handle(
        &mut self,
        cx: &mut Cx,
        (eff, ty): (usize, T),
        nest: usize,
        ind: usize,
        n: &str,
        out: &mut String,
    ) {
        let pad = " ".repeat(ind);
        let outer = cx.clone();
        cx.seen[eff].push(ty);
        // 2回再開する節は、状態で数え下ろす。1回ごとに仕事が倍になる
        let twice = self.effs[eff].multi && self.c.chance(60);
        let state = twice || self.c.chance(35);
        writeln!(out, "{pad}handle (fn () ->").unwrap();
        if nest > 0 {
            let label = (self.c.below(2), self.ty());
            self.handle(cx, label, nest - 1, ind + 6, n, out);
        } else {
            self.body(cx, ind + 6, n, out);
        }
        out.truncate(out.trim_end().len());
        let (from, s) = if state {
            let from = if twice {
                1 + self.c.below(2)
            } else {
                self.c.below(9)
            };
            (format!(" from {from}"), " s")
        } else {
            (String::new(), "")
        };
        writeln!(out, ") (){from} with").unwrap();
        let k = 2 + self.c.below(50);
        // `optimize`が複製する節の大きさには上限がある
        let long = if self.c.chance(30) {
            " + 1".repeat(45)
        } else {
            String::new()
        };
        let answer = |n: &str| match state {
            true => format!("{n} * {k} + s"),
            false => format!("{n} * {k} + 1"),
        };
        let resume = |v: String| match state {
            true => format!("k {v} (s + 1)"),
            false => format!("k {v}"),
        };
        let bar = format!("{pad}  |");
        let in_place = !state && !self.effs[eff].multi && self.c.chance(45);
        let one = ty.value(&answer("x"));
        if in_place {
            writeln!(
                out,
                "{bar} fn ask{eff} x -> {}",
                ty.value(&(answer("x") + &long))
            )
            .unwrap();
        } else if twice {
            let two = ty.value(&format!("x + {k}"));
            writeln!(
                out,
                "{bar} ctl ask{eff} x k s -> if s > 0 then (k {one} (s - 1) * 3 + k {two} (s - 1){long}) % 10007 else k {one} 0"
            )
            .unwrap();
        } else {
            let after = match self.c.below(3) {
                0 => String::new(),
                1 => format!(" + {k}"),
                _ => self
                    .callback(&outer, "(x % 50)")
                    .map_or(String::new(), |t| format!(" + {t}")),
            };
            writeln!(
                out,
                "{bar} ctl ask{eff} x k{s} -> {}{after}{long}",
                resume(one)
            )
            .unwrap();
        }
        if self.effs[eff].take {
            let number = format!("{} + {k}", ty.number("x"));
            if state {
                let next = if twice { "s" } else { "s * 2 % 97" };
                writeln!(
                    out,
                    "{bar} ctl take{eff} x k s -> k ({number} + s) ({next})"
                )
                .unwrap();
            } else {
                writeln!(out, "{bar} fn take{eff} x -> {number}").unwrap();
            }
        }
        if self.effs[eff].quit {
            writeln!(
                out,
                "{bar} ctl quit{eff} x{s} -> {} * 7 + {k}",
                ty.number("x")
            )
            .unwrap();
        }
        if state {
            writeln!(out, "{bar} return r s -> (r * 5 + s) % 10007").unwrap();
        } else if self.c.chance(40) {
            writeln!(out, "{bar} return r -> r * 5 + {k}").unwrap();
        }
    }

    fn main(&mut self, out: &mut String) {
        let mut cx = Cx {
            seen: [Vec::new(), Vec::new()],
            callback: None,
            fuel: None,
            upto: self.layers.len(),
            calls: if self.effs.iter().any(|e| e.multi) {
                2
            } else {
                3
            },
        };
        let r = self.name("t");
        writeln!(out, "  let {r} =").unwrap();
        let handlers = 2 + self.c.below(2);
        let label = (self.c.below(2), self.ty());
        self.handle(&mut cx, label, handlers - 1, 6, "1", out);
        writeln!(out, "  println (show {r})").unwrap();
    }
}
