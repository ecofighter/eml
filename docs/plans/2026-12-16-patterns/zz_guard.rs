use eml_lir::Pass;
use crate::common::passes_text;

const HEAD: &str = "layout T { K(int, obj), E(obj) }
layout Prelude.Bool { False, True }
fn entry$main() -> unit {
  return ()
}
fn guardf(n.0: int) -> enum {
  return #1
}
fn closef(h.0: obj lin) -> unit {
  let u.1: unit = drop h.0
  return ()
}
fn g(t.0: obj lin) -> int {
  switch t.0 T { #0(n.1: int, h.2: obj lin) -> b1, #1(h.3: obj lin) -> b2 }
b1:
  let u.4: unit = call closef(h.2)
  return n.1
b2:
  let u.5: unit = call closef(h.3)
  return 0
}
";

// G2: guard at the leaf, only the root lives across the guard; true path re-reads h with a refining unpack.
const G2_GOOD: &str = "fn f(t.0: obj lin) -> int {
  switch t.0 T { #0(n.1: int, h.2: obj lin) -> b1, _ -> b2 }
b1:
  let c.3: enum = call guardf(n.1)
  switch c.3 Prelude.Bool { #0 -> b3, #1 -> b4 }
b2:
  jump b6(t.0)
b3:
  jump b6(t.0)
b4:
  unpack t.0 T #0(n.5: int, h.6: obj lin)
  jump b5(n.1, h.6)
b5(m.7: int, k.8: obj lin):
  let u.9: unit = call closef(k.8)
  return m.7
b6(o.10: obj lin):
  let r.11: int = call g(o.10)
  return r.11
}
";

// Bad: the leaf's lin field h lives across the guard and the guard's slow path captures root and field.
const LIVE_ACROSS: &str = "fn kf(t.0: obj lin, h.1: obj lin, c.2: enum) -> int {
  switch c.2 Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  let u.6: unit = drop h.1
  let r.3: int = call g(t.0)
  return r.3
b2:
  let u.4: unit = drop t.0
  let u.5: unit = call closef(h.1)
  return 1
}
fn f(t.0: obj lin) -> int {
  switch t.0 T { #0(n.1: int, h.2: obj lin) -> b1, _ -> b2 }
b1:
  let c.3: enum = call guardf(n.1)
  let y.15: int = prim yielding()
  switch y.15 { 0 -> b3, _ -> b4 }
b2:
  jump b8(t.0)
b3:
  switch c.3 Prelude.Bool { #0 -> b5, #1 -> b6 }
b4:
  let k.12: tobj lin = closure kf(t.0, h.2)
  let u.13: unit = drop k.12
  return 0
b5:
  jump b8(t.0)
b6:
  jump b7(n.1, h.2)
b7(m.7: int, k.8: obj lin):
  let u.9: unit = call closef(k.8)
  return m.7
b8(o.10: obj lin):
  let r.11: int = call g(o.10)
  return r.11
}
";

#[test]
fn zz_g2_good() {
    println!("{}", passes_text(&format!("{HEAD}{G2_GOOD}"), Pass::Reuse));
}

#[test]
fn zz_live_across() {
    println!("{}", passes_text(&format!("{HEAD}{LIVE_ACROSS}"), Pass::Reuse));
}

const HEAD2: &str = "layout U { P(obj), Q(obj) }
layout T { K(int, obj), E(obj) }
layout Prelude.Bool { False, True }
fn entry$main() -> unit {
  return ()
}
fn guardf(n.0: int) -> enum {
  return #1
}
fn closef(h.0: obj lin) -> unit {
  let u.1: unit = drop h.0
  return ()
}
";

// | K n (P h) if guardf n -> closef h; n     (row 0, guarded, binds lin h two levels deep)
// | K n (P h) -> closef h; 1                 (row 1)
// | K n (Q h) -> closef h; 2                 (row 2)
// | E h -> closef h; 3                       (row 3)
// After the guard only t.0 (root) is live; both edges re-read with refining unpacks.
const NESTED: &str = "fn f(t.0: obj lin) -> int {
  switch t.0 T { #0(n.1: int, u.2: obj lin) -> b1, #1(h.3: obj lin) -> b2 }
b1:
  switch u.2 U { #0(h.4: obj lin) -> b3, #1(h.5: obj lin) -> b4 }
b2:
  jump b9(h.3)
b3:
  let c.6: enum = call guardf(n.1)
  switch c.6 Prelude.Bool { #0 -> b5, #1 -> b6 }
b4:
  jump b8(h.5)
b5:
  unpack t.0 T #0(n.10: int, u.11: obj lin)
  unpack u.11 U #0(h.12: obj lin)
  jump b7(h.12)
b6:
  unpack t.0 T #0(n.13: int, u.14: obj lin)
  unpack u.14 U #0(h.15: obj lin)
  jump b10(n.1, h.15)
b7(h.16: obj lin):
  let x.17: unit = call closef(h.16)
  return 1
b8(h.18: obj lin):
  let x.19: unit = call closef(h.18)
  return 2
b9(h.20: obj lin):
  let x.21: unit = call closef(h.20)
  return 3
b10(m.22: int, h.23: obj lin):
  let x.24: unit = call closef(h.23)
  return m.22
}
";

#[test]
fn zz_nested() {
    println!("{}", passes_text(&format!("{HEAD2}{NESTED}"), Pass::Reuse));
}

// O: open at the guard. After the leaf no code uses t.0; `other` gets a rebuilt value.
// The guard's slow path captures the fields only (emulated by a closure over n, h).
const OPEN: &str = "fn kf(n.0: int, h.1: obj lin, c.2: enum) -> int {
  switch c.2 Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  let w.3: obj lin = con T #0(n.0, h.1)
  let r.4: int = call g(w.3)
  return r.4
b2:
  let u.5: unit = call closef(h.1)
  return n.0
}
fn f(t.0: obj lin) -> int {
  switch t.0 T { #0(n.1: int, h.2: obj lin) -> b1, _ -> b2 }
b1:
  let c.3: enum = call guardf(n.1)
  let y.15: int = prim yielding()
  switch y.15 { 0 -> b3, _ -> b4 }
b2:
  jump b8(t.0)
b3:
  switch c.3 Prelude.Bool { #0 -> b5, #1 -> b6 }
b4:
  let k.12: tobj lin = closure kf(n.1, h.2)
  let u.13: unit = drop k.12
  return 0
b5:
  let w.14: obj lin = con T #0(n.1, h.2)
  jump b8(w.14)
b6:
  jump b7(n.1, h.2)
b7(m.7: int, k.8: obj lin):
  let u.9: unit = call closef(k.8)
  return m.7
b8(o.10: obj lin):
  let r.11: int = call g(o.10)
  return r.11
}
";

#[test]
fn zz_open() {
    println!("{}", passes_text(&format!("{HEAD}{OPEN}"), Pass::Reuse));
}
