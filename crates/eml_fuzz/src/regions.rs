//! 入れ子の領域と、領域の持ち主、名札、セル、セルを読む閉包の受け渡し。走った所で読んだ値は、失敗か`panic`が途中で捨てた
//! ブロックのものを除いて、出力する1つの数に行き着く。セルは違う数で始まるので、違う領域に届いた読みは出力に現れる。
//! 走った書き込みのうち`regSet`のものは、その場で読み返して確かめる。ほかの書き込みは、後で読まれたときだけ出力に
//! 現れる。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Write};

use crate::choice::Choices;
use crate::generate::Function;

/// 名前とテキスト。名指されるものを先に置き、`main`から届くものだけを書く。
const HELPERS: &[(&str, &str)] = &[
    ("RegAsk", "effect RegAsk where
  regAsk : Unit -> Int
"),
    ("RegCount", "effect RegCount where
  regCount : Int -> Int
"),
    ("RegStop", "effect RegStop where
  never regStop : Int -> a
"),
    ("RegFlip", "effect RegFlip where
  multi regFlip : Unit -> Bool
"),
    ("RegPause", "effect RegPause where
  regPause : Unit -> Unit
"),
    ("regChoose", "effect RegChoose where
  multi regChoose : Unit -> Bool
"),
    ("RegAct", "effect RegAct h where
  regAct : Ref h Int -> Int
"),
    ("RegBox", "data RegBox = forall h. RegBox (Arena h) (Ref h Int)
"),
    ("RegTwin", "data RegTwin = forall h g. RegTwin (Arena h) (Ref h Int) (Arena g) (Ref g Int)
"),
    ("RegStep", "data RegStep <e> =
  | RegDone Int
  | RegPaused (once Unit -> <e> RegStep <e>)
"),
    // 書いた値を読み返す。書き込みがどの形のコードからも同じように消えても、報告になる
    ("regSet", "regSet : Ref h Int -> Int -> <Heap h, Panic> Unit
regSet x n =
  set x n
  if get x == n then () else panic \"lost\"
"),
    ("regBump", "regBump : Ref h Int -> <Heap h, Panic> Int
regBump x =
  regSet x (get x % 1000 + 1)
  get x
"),
    ("regWithTwo", "regWithTwo : Ref h Int -> Ref g Int -> (Int -> Int -> <Heap h, Heap g, Panic | e> Int) -> <Heap h, Heap g, Panic | e> Int
regWithTwo x y f = f (get x) (get y)
"),
    ("regKeep", "regKeep : Ref h Int -> (Unit -> <Heap h, Panic | e> Int) -> (Unit -> <Heap h, Panic | e> Int)
regKeep x f = f
"),
    ("regPick", "regPick : Bool -> a -> a -> a
regPick b x y = if b then x else y
"),
    ("regFresh", "regFresh : Region h -> Int -> (Ref h Int -> <Heap h, Panic | e> Int) -> <Heap h, Panic | e> Int
regFresh r n f = f (ref r n)
"),
    // 領域のchunkを何度も育て、前のchunkのセルを後から読む
    ("regFill", "regFill : Region h -> Int -> Ref g Int -> <Heap h, Heap g, Panic> Int
regFill r n x =
  if n == 0 then regBump x
  else
    let y = ref r n
    regFill r (n - 1) x + get y
"),
    ("regAlone", "regAlone : (Unit -> <Panic | e> Int) -> <Panic | e> Int
regAlone f =
  let New a = Arena.new ()
  finish a (fn r ->
    let x = ref r (f ())
    get x + f ())
"),
    ("regDeep", "regDeep : Int -> Ref h Int -> (Unit -> <Heap h, Panic | e> Int) -> <Heap h, Panic | e> Int
regDeep n x f =
  if n == 0 then f () + regBump x
  else
    let New a = Arena.new ()
    finish a (fn r ->
      let y = ref r n
      regDeep (n - 1) y (fn () -> f () + regBump y + get x))
"),
    ("regMake", "regMake : Int -> <Panic> RegBox
regMake n =
  let New a = Arena.new ()
  let (x, a) = within a (fn r -> ref r n)
  if n % 3 == 0 then RegBox a x
  else
    let RegBox a x = RegBox a x
    let (_, a) = within a (fn _ -> regBump x)
    RegBox a x
"),
    ("regStore", "regStore : Arena g -> Ref h Int -> <Panic> (Ref g (Unit -> <Heap h, Panic> Int), Arena g)
regStore a x = within a (fn r -> ref r (fn () -> regBump x))
"),
    ("regPass", "regPass : RegBox -> <Panic> RegBox
regPass b =
  let RegBox a x = b
  let (_, a) = within a (fn _ -> regBump x)
  RegBox a x
"),
    ("regTwin", "regTwin : Int -> <Panic> RegTwin
regTwin n =
  let RegBox a x = regMake n
  let RegBox b y = regPass (regMake (n + 1))
  RegTwin a x b y
"),
    ("regDrain", "regDrain : List RegBox -> <Panic> Int
regDrain bs = match bs with
  | [] -> 0
  | RegBox a x :: rest -> finish a (fn _ -> regBump x) * 3 + regDrain rest
"),
    ("regUse", "regUse : Arena h -> Ref h Int -> (Unit -> <Heap h, Panic | e> Int) -> <Panic | e> (Int, Arena h)
regUse a x f =
  let (n, a) = within a (fn _ -> f () + regBump x)
  let (m, a) = within a (fn _ -> f ())
  (n * 3 + m, a)
"),
    // `Heap h`を持つ`multi`の継続をセルに入れ、同じ領域の中で2度再開する
    ("regResume", "regResume : Region h -> Int -> (Unit -> <Heap h, Panic | e> Int) -> <Heap h, Panic | e> Int
regResume r n f =
  let own = ref r n
  let saved = ref r None
  let first = handle (let b = regChoose () in if b then regBump own + f () else regBump own * 3) with
    | ctl regChoose () k ->
      set saved (Some k)
      n
    | return v -> v % 1000
  match get saved with
    | Some k -> first + k True * 5 + k False * 7 + get own
    | None -> first
"),
    ("regEach", "regEach : List (Unit -> <Panic | e> Int) -> <Panic | e> Int
regEach fs = match fs with
  | [] -> 0
  | f :: rest -> f () + regEach rest * 3
"),
    ("regThen", "regThen : (Unit -> <Panic | e> Int) -> (Unit -> <Panic | e> Int) -> (Unit -> <Panic | e> Int)
regThen f g = fn () -> f () * 3 + g ()
"),
    ("regLoop", "regLoop : Int -> (Int -> <Panic | e> Int) -> <Panic | e> Int
regLoop n f = if n == 0 then 0 else f n + regLoop (n - 1) f
"),
    ("regGo", "regGo : Ref h Int -> <Heap h, RegCount, Panic> Int
regGo x = regCount (get x) + regBump x
"),
    ("regQuery", "regQuery : Ref h Int -> <Heap h, RegAsk, Panic> Int
regQuery x = regAsk () + regBump x
"),
    ("regStuck", "regStuck : Ref h Int -> <Heap h, Panic> Int
regStuck x = if get x % 50 == 7 then panic \"stuck\" else regBump x
"),
    ("regCounting", "regCounting : Int -> (Unit -> <RegCount, Panic | e> Int) -> <Panic | e> Int
regCounting n f = handle f () from n with
  | fn regCount x s -> (s, (s * 3 + x) % 1009)
  | return v s -> v + s
"),
    ("regAsking", "regAsking : Int -> (Unit -> <RegAsk, Panic | e> Int) -> <Panic | e> Int
regAsking n f = handle f () with
  | fn regAsk () -> n
"),
    ("regStopping", "regStopping : (Unit -> <RegStop, Panic | e> Int) -> <Panic | e> Int
regStopping f = handle f () with
  | ctl regStop n -> n * 2
"),
    ("regFlipping", "regFlipping : (Unit -> <RegFlip, Panic | e> Int) -> <Panic | e> Int
regFlipping f = handle f () with
  | ctl regFlip () k -> k True * 2 + k False
"),
    ("regCatching", "regCatching : (Unit -> <Fail Int, Panic | e> Int) -> <Panic | e> Int
regCatching f = match to_result f with
  | Ok n -> n
  | Err n -> n * 2 + 1
"),
    ("regActing", "regActing : Ref h Int -> (Unit -> <RegAct h, Heap h, Panic | e> Int) -> <Heap h, Panic | e> Int
regActing x f = handle f () with
  | fn regAct y -> get y * 2 + regBump x
"),
    ("regHold", "regHold : (Unit -> <RegPause, Panic | e> Int) -> <Panic | e> RegStep <Panic | e>
regHold f = handle RegDone (f ()) with
  | ctl regPause () k -> RegPaused k
"),
    ("regFinish", "regFinish : RegStep <Panic | e> -> <Panic | e> Int
regFinish s = match s with
  | RegDone n -> n
  | RegPaused k -> regFinish (k ())
"),
];

/// 操作を扱うhandlerを持つ補助の関数と、式の中で効く操作の番号。
const HANDLERS: [&str; 5] = [
    "regCounting",
    "regAsking",
    "regStopping",
    "regFlipping",
    "regCatching",
];
const STOP: usize = 2;
const FLIP: usize = 3;
const FAIL: usize = 4;

/// 字下げがこの段より深い所では、数だけを書く。燃料はプログラムの大きさだけを抑え、閉包の中の閉包は燃料を減らさない。
/// 字下げは`DEEPEST + 2`段までで、1段が高々`LEVELS`段の入れ子になるので、上限 (docs/spec/grammar.mdの「文法上の補足」の
/// E0013の箇条) には届かない。
const DEEPEST: usize = 20;

/// 字下げの1段が足す、構文解析の入れ子の段の上限。
#[cfg(test)]
const LEVELS: usize = 8;

/// 閉包の中の仕事の上限。10個の呼び出しがそれぞれ10個の呼び出しに届く形を重ねると、仕事は段の数について指数で増え、
/// メモリの上限に届く。
const WORK: usize = 10_000;

/// 1つの所がこの回数より多く走りうるなら、形を出力しない。出力が多くなりすぎるためである。
const OFTEN: usize = 48;

/// この文言で始まる行は、形の名前を出力する。runは、出力された形だけを数える。
pub const REACHED: &str = "reached ";

#[derive(Clone, Default)]
struct Cx {
    regions: Vec<String>,
    cells: Vec<String>,
    /// セルを読み書きしうる、`Unit`を取る閉包。`multi`の操作は起こさない。
    thunks: Vec<String>,
    /// 次のブロックが終わるまでに使う、セルを読む式と閉包の呼び出し。
    owed: Vec<(String, String)>,
    /// 操作ごとに、いちばん内側のhandlerの外で開いている領域の数。
    handled: [Option<usize>; HANDLERS.len()],
    /// ここで開いている領域の数。
    opened: usize,
    /// ここが走りうる回数の見積もり。
    times: usize,
    /// `regPause`を扱うhandlerの中か。
    pausing: bool,
    /// `regAct`を扱うhandlerの中か。別の領域の`RegAct`を、1つのrowに並べない。
    acting: bool,
    /// `regFlip`の継続の中か。
    resumed: bool,
    /// 形を出力しないか。`par`の子のrowは`Panic`だけなので、出力できない。
    quiet: bool,
}

struct Gen<'a> {
    c: &'a mut Choices,
    fresh: usize,
    fuel: i32,
    /// セルの数によって、捕まえられない`panic`で止まるプログラムか。
    stuck: bool,
    /// 名指したセルと閉包。
    used: BTreeSet<String>,
    /// いま書いている閉包 (外では`main`) の仕事の見積もり。数の式を1つ計算する仕事を1とする。
    work: usize,
    /// 続きが走る回数。いちばん内側の`regFlipping`の中で`regFlip`を起こすたびに、倍になる。
    again: usize,
    /// 閉包を1度呼ぶ仕事。
    costs: BTreeMap<String, usize>,
}

/// 開いた領域の持ち主と、その領域のセル。
struct Owner {
    name: String,
    cells: Vec<String>,
    /// この持ち主で`within`を呼んだか。
    touched: bool,
}

impl Owner {
    fn new(name: String, cell: String, touched: bool) -> Owner {
        Owner {
            name,
            cells: vec![cell],
            touched,
        }
    }
}

/// 書いているブロック。
#[derive(Default)]
struct Block {
    out: String,
    pad: String,
    /// 形を出力するか。
    loud: bool,
    /// 終わりに畳む数。
    numbers: Vec<String>,
    owners: Vec<Owner>,
}

impl Block {
    fn line(&mut self, text: impl Display) {
        writeln!(self.out, "{}{text}", self.pad).unwrap();
    }

    /// 形`shape`を出力する文。
    fn say(&mut self, shape: &str) {
        if self.loud {
            self.line(format!("println \"{REACHED}{shape}\""));
        }
    }

    /// 数`value`を`n`に束ねる文。
    fn bind(&mut self, n: String, value: String) {
        self.line(format!("let {n} = {value}"));
        self.numbers.push(n);
    }
}

/// エフェクト、data型、関数と、`main`のはじめに置く行。
pub fn regions(c: &mut Choices) -> (Vec<Function>, String) {
    let functions = HELPERS.iter().map(|&(name, text)| Function {
        name: name.into(),
        text: format!("{text}\n"),
        shapes: BTreeSet::new(),
    });
    let mut g = Gen {
        fuel: 8 + c.below(24) as i32,
        stuck: c.chance(8),
        c,
        fresh: 0,
        used: BTreeSet::new(),
        work: 0,
        again: 1,
        costs: BTreeMap::new(),
    };
    let mut cx = Cx {
        times: 1,
        // `IO`のないコードだけを変えるパスの誤りは、出力が隠す。半分のプログラムは、形を出力しない
        quiet: g.c.chance(50),
        ..Cx::default()
    };
    let value = if g.c.chance(20) {
        // 再開のたびに、領域を開いて閉じる
        cx.times = 2;
        cx.resumed = true;
        cx.handled[FLIP] = Some(0);
        let body = g.region(&cx, 2);
        format!("regFlipping (fn () -> let b = regFlip () in (if b then 1 else 2) + {body})")
    } else {
        g.region(&cx, 2)
    };
    (functions.collect(), format!("  println (show ({value}))\n"))
}

impl Gen<'_> {
    fn name(&mut self, prefix: &str) -> String {
        self.fresh += 1;
        format!("{prefix}{}", self.fresh)
    }

    fn one(&mut self, names: &[String]) -> String {
        let name = self.c.pick(names).clone();
        self.used.insert(name.clone());
        name
    }

    /// 閉包`f`を呼ぶ仕事を足す。足すと`WORK`を超えるなら、足さずに`false`を返す。
    fn call(&mut self, cx: &Cx, f: &str) -> bool {
        let more = cx.times * self.again * self.costs.get(f).unwrap_or(&1);
        let fits = self.work + more <= WORK;
        if fits {
            self.work += more;
        }
        fits
    }

    /// `regFlip`を起こせるか。1つのhandlerの中で何度も起こすと、続きの走る回数が倍々に増える。
    fn can_flip(&self, cx: &Cx) -> bool {
        cx.handled[FLIP].is_some() && self.again < 32
    }

    fn lambda(&mut self, cx: &Cx, params: &str, ind: usize) -> String {
        format!("(fn {params} ->\n{})", self.block(cx, ind + 1))
    }

    /// 新しい領域を開いて終える式。領域は`multi`の継続に入れないので、中では外の`regFlip`を起こさない。
    fn region(&mut self, cx: &Cx, ind: usize) -> String {
        let (own, r) = (self.name("a"), self.name("rg"));
        let mut inner = opened(cx, &r);
        inner.resumed = false;
        let body = self.lambda(&inner, &r, ind);
        let mut text = format!("(let New {own} = Arena.new () in finish {own} {body})");
        if cx.opened > 0 {
            text = reached(cx, "two regions at once", text);
        }
        if cx.resumed {
            text = reached(cx, "multi around a region", text);
        }
        text
    }

    /// `par`の子。分けた仕事は、左の子が関数の入口を`BEAT`回より多く通ってから、ほかのworkerに渡る。
    fn child(&mut self, cx: &Cx, text: &str) -> String {
        let spin = if cx.times <= OFTEN && self.c.chance(85) {
            "let _ = spin 5000 1 in "
        } else {
            ""
        };
        format!("(fn () -> {spin}{text})")
    }

    fn simple(&mut self, cx: &Cx) -> String {
        if !cx.cells.is_empty() && self.c.chance(75) {
            let x = self.one(&cx.cells);
            let mut ways = vec![format!("get {x}"), format!("regBump {x}")];
            let ops = [
                format!("regGo {x}"),
                format!("regQuery {x}"),
                leave(cx, STOP, &x, &format!("regBump {x}")),
                format!("(if regFlip () then regBump {x} else 0 - get {x})"),
                leave(cx, FAIL, &x, &format!("regBump {x}")),
            ];
            for (at, op) in ops.into_iter().enumerate() {
                if cx.handled[at].is_some() && (at != FLIP || self.can_flip(cx)) {
                    ways.push(op);
                }
            }
            if self.stuck {
                ways.push(format!("regStuck {x}"));
            }
            let way = self.c.pick(&ways).clone();
            if way.contains("regFlip") {
                self.again *= 2;
            }
            return way;
        }
        if !cx.thunks.is_empty() && self.c.chance(60) {
            let f = self.one(&cx.thunks);
            if self.call(cx, &f) {
                return format!("{f} ()");
            }
        }
        self.c.below(10).to_string()
    }

    /// 数の式。どれも`Panic`を起こしうる。
    fn number(&mut self, cx: &Cx, ind: usize) -> String {
        self.fuel -= 1;
        self.work += cx.times * self.again;
        if self.fuel <= 0 || ind > DEEPEST || self.c.chance(20) {
            return self.simple(cx);
        }
        let flip = if self.can_flip(cx) { 12 } else { 0 };
        let text = match self.c.weighted(&[3, 6, 3, 2, 2, 4, 7, 5, 2, flip, 2, 3]) {
            0 => {
                let (a, b) = (self.number(cx, ind + 1), self.number(cx, ind + 1));
                format!("{a} + {b}")
            }
            1 => self.region(cx, ind),
            2 if !cx.cells.is_empty() => {
                let (x, y) = (self.one(&cx.cells), self.one(&cx.cells));
                let both = format!("{} {}", self.name("n"), self.name("n"));
                format!("regWithTwo {x} {y} {}", self.lambda(cx, &both, ind))
            }
            3 if !cx.cells.is_empty() => {
                let x = self.one(&cx.cells);
                let body = self.lambda(&held(cx), "()", ind);
                format!("regDeep {} {x} {body}", self.c.below(4))
            }
            4 => {
                let (n, rounds) = (self.name("n"), 1 + self.c.below(3));
                let body = self.lambda(&repeated(cx, rounds), &n, ind);
                format!("regLoop {rounds} {body}")
            }
            5 if !cx.regions.is_empty() => {
                let (r, x) = (self.one(&cx.regions), self.name("x"));
                let n = self.fresh;
                let mut inner = cx.clone();
                cell(&mut inner, x.clone());
                format!("regFresh {r} {n} {}", self.lambda(&inner, &x, ind))
            }
            6 => {
                let at = self.c.weighted(&[2, 2, 3, 4, 4]);
                let mut inner = repeated(cx, if at == FLIP { 2 } else { 1 });
                inner.handled[at] = Some(cx.opened);
                let seed = if at < 2 {
                    format!(" {}", self.c.below(10))
                } else {
                    String::new()
                };
                // `multi`の継続は、`once`の操作のhandlerをまたがない
                inner.pausing &= at != FLIP;
                let again = self.again;
                let body = self.lambda(&inner, "()", ind);
                if at == FLIP {
                    self.again = again;
                }
                format!("{}{seed} {body}", HANDLERS[at])
            }
            8 if !cx.regions.is_empty() => {
                let r = self.one(&cx.regions);
                let mut inner = held(&repeated(cx, 2));
                inner.pausing = false;
                let body = self.lambda(&inner, "()", ind);
                let text = format!("regResume {r} {} {body}", self.c.below(10));
                reached(cx, "stored multi continuation", text)
            }
            // 再開のたびに、枝の中で新しい領域を開きうる
            9 => {
                let mut inner = repeated(cx, 2);
                inner.resumed = true;
                self.again *= 2;
                let (a, b) = (self.number(&inner, ind + 1), self.number(&inner, ind + 1));
                let text = format!("if regFlip () then {a} else {b}");
                match cx.handled[FLIP] {
                    Some(1..) => reached(cx, "multi inside a region", text),
                    _ => text,
                }
            }
            10 if !cx.cells.is_empty() && !cx.acting => {
                let (x, f) = (self.one(&cx.cells), self.name("f"));
                let mut inner = cx.clone();
                inner.acting = true;
                thunk(&mut inner, f.clone());
                let pad = "  ".repeat(ind + 1);
                let body = self.block(&inner, ind + 1);
                format!("regActing {x} (fn () ->\n{pad}let {f} = fn () -> regAct {x}\n{body})")
            }
            11 if !cx.regions.is_empty() && !cx.cells.is_empty() => {
                let (r, x) = (self.one(&cx.regions), self.one(&cx.cells));
                let n = self.c.below(60);
                let text = format!("regFill {r} {n} {x}");
                // 最初のchunkは15個のセルを持つ
                if n > 15 {
                    reached(cx, "region of many cells", text)
                } else {
                    text
                }
            }
            _ if !cx.thunks.is_empty() => {
                let (f, g) = (self.one(&cx.thunks), self.one(&cx.thunks));
                // どの道も、どちらの閉包も2度までしか呼ばない
                for f in [&f, &f, &g] {
                    if !self.call(cx, f) {
                        return self.simple(cx);
                    }
                }
                // 閉包のrowに領域を足したり、2つの閉包の領域を合わせたりする所では、違う領域を選びうるので包む
                // (docs/spec/types.mdの「隠した領域」)
                let text = match self.c.below(4) {
                    0 if !cx.cells.is_empty() => {
                        format!("regKeep {} (fn () -> {f} ()) ()", self.one(&cx.cells))
                    }
                    1 => format!("regEach [fn () -> {f} (), fn () -> {g} (), fn () -> {f} ()]"),
                    2 => return format!("(regAlone {f})"),
                    _ => format!("regThen (fn () -> {f} ()) (fn () -> {g} ()) ()"),
                };
                reached(cx, "functions over region rows", text)
            }
            _ => {
                let body = self.lambda(&held(&repeated(cx, 2)), "()", ind);
                format!("regAlone {body}")
            }
        };
        format!("({text})")
    }

    fn block(&mut self, outer: &Cx, ind: usize) -> String {
        let mut cx = outer.clone();
        let mut b = Block {
            pad: "  ".repeat(ind),
            loud: seen(outer),
            ..Block::default()
        };
        if cx.pausing && self.c.chance(45) {
            b.say("paused region");
            b.line("regPause ()");
        }
        if let Some(outside) = cx.handled[FLIP]
            && self.can_flip(&cx)
            && self.c.chance(70)
        {
            self.again *= 2;
            let mut value = "(if regFlip () then 2 else 5)".to_string();
            if outside > 0 {
                value = reached(&cx, "multi inside a region", value);
            }
            b.bind(self.name("n"), value);
        }
        // 外側の領域は必ず走るので、文を多く置く
        let lines = match outer.opened {
            _ if ind > DEEPEST => 0,
            1 => 5 + self.c.below(5),
            _ => self.c.below(6),
        };
        for _ in 0..lines {
            match self.c.weighted(&[6, 2, 3, 3, 2, 4, 7, 1]) {
                0 if !cx.regions.is_empty() => {
                    let (r, x) = (self.one(&cx.regions), self.name("x"));
                    b.line(format!("let {x} = ref {r} {}", self.fresh));
                    cell(&mut cx, x);
                }
                1 if !cx.regions.is_empty() && !cx.thunks.is_empty() => {
                    let (r, f) = (self.one(&cx.regions), self.one(&cx.thunks));
                    let (x, g) = (self.name("x"), self.name("f"));
                    b.line(format!("let {x} = ref {r} (fn () -> {f} ())"));
                    b.line(format!("let {g} = fn () -> (get {x}) ()"));
                    let cost = self.costs.get(&f).copied().unwrap_or(1);
                    self.costs.insert(g.clone(), cost);
                    thunk(&mut cx, g);
                }
                2 => {
                    let f = self.name("f");
                    let mut inner = held(&cx);
                    inner.owed.clear();
                    let work = std::mem::take(&mut self.work);
                    let body = self.block(&inner, ind + 1);
                    let cost = self.work / (cx.times * self.again);
                    self.costs.insert(f.clone(), cost.max(1));
                    self.work = work;
                    b.line(format!("let {f} = fn () ->\n{body}"));
                    thunk(&mut cx, f);
                }
                3 => {
                    let value = self.number(&unowed(&cx), ind);
                    let n = self.name("n");
                    b.bind(n.clone(), value);
                    if !cx.cells.is_empty() {
                        let set = ["set", "regSet"][self.c.below(2)];
                        let x = self.one(&cx.cells);
                        b.line(format!("{set} {x} ({n} % 1000)"));
                    }
                }
                // 継続は、止まった所の領域をいくつも持ち、別の領域の中で再開する
                4 if cx.handled[FLIP].is_none() && !cx.pausing => {
                    let s = self.name("s");
                    let mut inner = unowed(&cx);
                    inner.pausing = true;
                    let body = self.region(&inner, ind + 1);
                    b.line(format!("let {s} = regHold (fn () -> {body})"));
                    for x in &cx.cells {
                        b.line(format!("regSet {x} (get {x} % 1000 + 3)"));
                    }
                    let value = format!(
                        "(let New a = Arena.new () in finish a (fn r -> let y = ref r 4 in regFinish {s} + get y))"
                    );
                    b.bind(self.name("n"), value);
                }
                5 if self.fuel > 0 => {
                    self.open(&mut b);
                    cx = held(&cx);
                }
                6 if !b.owners.is_empty() => {
                    self.owned(&unowed(&cx), ind, &mut b);
                }
                // 子のrowは`Panic`だけなので、子は自分の開いた領域のほかには触れない
                7 => {
                    let (n, m, alone) = (self.name("n"), self.name("n"), alone(&cx));
                    let (f, g) = (self.region(&alone, ind + 1), self.region(&alone, ind + 1));
                    let (f, g) = (self.child(&cx, &f), self.child(&cx, &g));
                    b.line(format!("let ({n}, {m}) = par {f} {g}"));
                    b.say("region in a par child");
                    b.numbers.extend([n, m]);
                }
                _ => {}
            }
        }
        while !b.owners.is_empty() {
            let at = self.c.below(b.owners.len());
            if at + 1 < b.owners.len() {
                b.say("non-nested lifetimes");
            }
            let owner = b.owners.remove(at);
            self.end(&unowed(&cx), ind, owner, &mut b);
        }
        // 持ち主を手放したので、`multi`の操作をまた起こせる
        cx.handled = outer.handled;
        let value = self.number(&unowed(&cx), ind);
        b.bind(self.name("n"), value);
        // 名指されなかったセルを読み、閉包を呼ぶ。呼ばない閉包の中は、何も確かめない
        for (name, mut value) in std::mem::take(&mut cx.owed) {
            if !self.used.contains(&name) && self.call(&cx, &name) {
                if value.ends_with("()") && self.c.chance(40) {
                    value = format!("regPick True (fn () -> {value}) (fn () -> {value}) ()");
                    value = reached(&cx, "functions over region rows", value);
                }
                b.bind(self.name("n"), value);
            }
        }
        for at in [STOP, FAIL] {
            if cx.handled[at].is_some() && !cx.cells.is_empty() && self.c.chance(50) {
                let (x, last) = (self.one(&cx.cells), self.fold(&mut b));
                let value = leave(&cx, at, &x, &format!("regBump {x} + {last}"));
                b.bind(self.name("n"), value);
            }
        }
        let last = self.fold(&mut b);
        format!("{}{}{last}", b.out, b.pad)
    }

    /// 束ねた数を1つずつ畳み、1つにする文。1つの式に重ねると、入れ子が行の数だけ深くなる。
    fn fold(&mut self, b: &mut Block) -> String {
        let mut last = "0".to_string();
        for n in std::mem::take(&mut b.numbers) {
            let next = self.name("n");
            b.line(format!("let {next} = ({last} * 7 + {n}) % 10007"));
            last = next;
        }
        b.numbers.push(last.clone());
        last
    }

    /// 領域を開く文。持ち主はこのブロックの終わりまでに手放す。
    fn open(&mut self, b: &mut Block) {
        let (name, x) = (self.name("a"), self.name("x"));
        let n = self.fresh;
        match self.c.weighted(&[3, 2, 2]) {
            0 => {
                b.line(format!("let New {name} = Arena.new ()"));
                b.line(format!(
                    "let ({x}, {name}) = within {name} (fn r -> ref r {n})"
                ));
                b.owners.push(Owner::new(name, x, true));
            }
            1 => {
                b.line(format!("let RegBox {name} {x} = regMake {n}"));
                b.say("owner in data");
                b.owners.push(Owner::new(name, x, false));
            }
            _ => {
                let (c, y) = (self.name("a"), self.name("x"));
                b.line(format!("let RegTwin {name} {x} {c} {y} = regTwin {n}"));
                b.say("two regions in one box");
                b.owners.push(Owner::new(name, x, false));
                b.owners.push(Owner::new(c, y, false));
            }
        }
    }

    /// 持ち主`owner`の領域に触れる本体。
    fn inside(&mut self, cx: &Cx, ind: usize, owner: &Owner) -> String {
        let r = self.name("rg");
        let mut inner = opened(cx, &r);
        inner.cells.extend(owner.cells.iter().cloned());
        self.lambda(&inner, &r, ind)
    }

    /// 開いた領域の1つか2つに触り、数を束ねる文。
    fn owned(&mut self, cx: &Cx, ind: usize, b: &mut Block) {
        let n = self.name("n");
        let at = self.c.below(b.owners.len());
        let a = b.owners[at].name.clone();
        let x = self.one(&b.owners[at].cells);
        if std::mem::replace(&mut b.owners[at].touched, true) {
            b.say("within again");
        }
        if b.owners.len() > 1 && self.c.chance(50) {
            let other = (at + 1 + self.c.below(b.owners.len() - 1)) % b.owners.len();
            let (d, c) = (b.owners[other].name.clone(), self.name("c"));
            b.owners[other].touched = true;
            b.line(format!("let ({c}, {d}) = regStore {d} {x}"));
            b.line(format!("let (({n}, {d}), {a}) = within {a} (fn _ -> within {d} (fn _ -> (get {c}) () + get {x}))"));
            b.say("closure in another arena");
            return b.numbers.push(n);
        }
        match self.c.weighted(&[3, 5, 4, 2, 7]) {
            0 => {
                let y = self.name("x");
                let first = self.fresh;
                b.line(format!(
                    "let ({y}, {a}) = within {a} (fn r -> ref r {first})"
                ));
                b.line(format!(
                    "let ({n}, {a}) = within {a} (fn _ -> regBump {y} + get {x})"
                ));
                b.owners[at].cells.push(y);
            }
            1 => {
                let body = self.inside(cx, ind, &b.owners[at]);
                b.line(format!("let ({n}, {a}) = within {a} {body}"));
            }
            2 => {
                let mut inner = held(&repeated(cx, 2));
                inner.cells.extend(b.owners[at].cells.iter().cloned());
                inner.opened += 1;
                let body = self.lambda(&inner, "()", ind);
                b.line(format!("let ({n}, {a}) = regUse {a} {x} {body}"));
                b.say("owner through a function");
            }
            // 箱に入れ直して開くと別の領域になるので、前のセルはもう読めない
            3 => {
                let (c, y) = (self.name("a"), self.name("x"));
                b.line(format!("let RegBox {c} {y} = regPass (RegBox {a} {x})"));
                b.say("owner in data");
                b.owners[at] = Owner::new(c, y, true);
                return;
            }
            // 渡した持ち主がほかのworkerへ移るのは、右の子に渡したときである
            _ => {
                let m = self.name("n");
                let mine = self.inside(&alone(cx), ind + 1, &b.owners[at]);
                let other = self.region(&alone(cx), ind + 1);
                let mine = self.child(cx, &format!("within {a} {mine}"));
                let other = self.child(cx, &other);
                if self.c.chance(25) {
                    b.line(format!("let (({n}, {a}), {m}) = par {mine} {other}"));
                } else {
                    b.line(format!("let ({m}, ({n}, {a})) = par {other} {mine}"));
                }
                b.say("owner in a par child");
                b.numbers.push(m);
            }
        }
        b.numbers.push(n);
    }

    /// 持ち主を手放す文。中身を読まずに手放すと、それまでの書き込みが確かめられないので、先に読む。
    fn end(&mut self, cx: &Cx, ind: usize, owner: Owner, b: &mut Block) {
        let a = &owner.name;
        let way = self.c.weighted(&[3, 3, 12, 3]);
        if way == 2 {
            let body = self.inside(cx, ind, &owner);
            return b.bind(self.name("n"), format!("finish {a} {body}"));
        }
        let n = self.name("n");
        let read: Vec<String> = owner.cells.iter().map(|x| format!("get {x}")).collect();
        let read = read.join(" + ");
        b.line(format!("let ({n}, {a}) = within {a} (fn _ -> {read})"));
        b.numbers.push(n);
        if way < 2 {
            let close = ["Arena.close", "drop"][way];
            b.line(format!("{close} {a}"));
        } else {
            let (x, n) = (self.one(&owner.cells), self.fresh);
            let value = format!("regDrain [regMake {n}, RegBox {a} {x}, regMake 3]");
            b.bind(self.name("n"), value);
            b.say("owner in data");
        }
    }
}

fn seen(cx: &Cx) -> bool {
    !cx.quiet && cx.times <= OFTEN
}

/// 形`shape`を出力してから、`text`の値になる式。
fn reached(cx: &Cx, shape: &str, text: String) -> String {
    if seen(cx) {
        format!("(let _ = println \"{REACHED}{shape}\" in {text})")
    } else {
        text
    }
}

/// セル`x`の値によって、`value`を渡す`never`の操作`at`で抜ける数の式。
fn leave(cx: &Cx, at: usize, x: &str, value: &str) -> String {
    let word = if at == STOP { "regStop" } else { "fail" };
    let mut text = format!("{word} ({value})");
    if cx.handled[at].is_some_and(|outside| outside < cx.opened) {
        text = reached(cx, "failure over a region", text);
    }
    format!("(if get {x} % 2 == 1 then {text} else regBump {x})")
}

fn cell(cx: &mut Cx, x: String) {
    cx.owed.push((x.clone(), format!("get {x}")));
    cx.cells.push(x);
}

fn thunk(cx: &mut Cx, f: String) {
    cx.owed.push((f.clone(), format!("{f} ()")));
    cx.thunks.push(f);
}

/// 中のブロックに、このブロックの使い残しを渡さない。
fn unowed(cx: &Cx) -> Cx {
    Cx {
        owed: Vec::new(),
        ..cx.clone()
    }
}

fn repeated(cx: &Cx, times: usize) -> Cx {
    Cx {
        times: cx.times * times,
        ..cx.clone()
    }
}

/// 領域の持ち主を持ったまま走る所と、何度も呼びうる閉包の中。`multi`の操作を起こせない。
fn held(cx: &Cx) -> Cx {
    let mut cx = cx.clone();
    cx.handled[FLIP] = None;
    cx
}

/// 名札`r`の領域の中。
fn opened(cx: &Cx, r: &str) -> Cx {
    let mut cx = held(cx);
    cx.opened += 1;
    cx.regions.push(r.into());
    cx
}

/// `par`の子の中。外のセルにもhandlerにも触れない。
fn alone(cx: &Cx) -> Cx {
    Cx {
        opened: cx.opened,
        times: cx.times,
        quiet: true,
        ..Cx::default()
    }
}

#[cfg(test)]
mod tests {
    use eml_test_support::parse_clean;

    use super::*;

    /// 字下げごとの入れ子が`LEVELS`に収まるので、`DEEPEST`が入れ子の上限を守る。
    #[test]
    fn the_nesting_stays_below_the_limit() {
        // `main`の本体の、字下げの外にある段
        let around = 12;
        let worst = LEVELS * (DEEPEST + 1) + around;
        assert!(worst < 256);
        for index in 0..300 {
            let (_, line) = regions(&mut Choices::new(1, index));
            let indent = |line: &str| (line.len() - line.trim_start().len()) / 2;
            let deepest = line.lines().map(indent).max().unwrap();
            assert!(deepest <= DEEPEST + 2, "{line}");
            // 残りの段をどれも括弧で埋めても、まだ入る
            let spare = 256 - (LEVELS * (deepest - 1) + around);
            let value = line.strip_prefix("  println (show (").unwrap();
            let value = value.strip_suffix("))\n").unwrap();
            let (open, close) = ("(".repeat(spare), ")".repeat(spare));
            parse_clean(&format!(
                "main () =\n  println (show ({open}{value}{close}))\n"
            ));
        }
    }
}
