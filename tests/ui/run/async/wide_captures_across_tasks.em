-- 生の`int`と`float`のフィールドを持つ環境を捕まえた閉包を、ほかのworkerのタスクが動かす。始めたタスクも同じ環境を使い
-- 続けるので、環境はworkerの間で共有する物体になる (docs/spec/core-ir.mdの「ローカル関数の持ち上げ」、
-- docs/spec/stdlib.mdの「`std.Async`」)。
import std.Async (Async)
import std.Float

body : Int -> Float -> <IO, Panic, Async> Unit
body b d =
  let c0 = b; let c1 = b; let c2 = b; let c3 = b; let c4 = b; let c5 = b; let c6 = b; let c7 = b; let c8 = b; let c9 = b; let c10 = b; let c11 = b
  let c12 = b; let c13 = b; let c14 = b; let c15 = b; let c16 = b; let c17 = b; let c18 = b; let c19 = b; let c20 = b; let c21 = b; let c22 = b; let c23 = b
  let c24 = b; let c25 = b; let c26 = b; let c27 = b; let c28 = b; let c29 = b; let c30 = b; let c31 = b; let c32 = b; let c33 = b; let c34 = b; let c35 = b
  let c36 = b; let c37 = b; let c38 = b; let c39 = b; let c40 = b; let c41 = b; let c42 = b; let c43 = b; let c44 = b; let c45 = b; let c46 = b; let c47 = b
  let c48 = b; let c49 = b; let c50 = b; let c51 = b; let c52 = b; let c53 = b; let c54 = b; let c55 = b; let c56 = b; let c57 = b; let c58 = b; let c59 = b
  let c60 = b; let c61 = b; let c62 = b; let c63 = b; let c64 = b; let c65 = b; let c66 = b; let c67 = b; let c68 = b; let c69 = b; let c70 = b; let c71 = b
  let c72 = b; let c73 = b; let c74 = b; let c75 = b; let c76 = b; let c77 = b; let c78 = b; let c79 = b; let c80 = b
  let f0 = d; let f1 = d; let f2 = d; let f3 = d; let f4 = d; let f5 = d; let f6 = d; let f7 = d; let f8 = d; let f9 = d; let f10 = d; let f11 = d
  let f12 = d; let f13 = d; let f14 = d; let f15 = d; let f16 = d; let f17 = d; let f18 = d; let f19 = d; let f20 = d; let f21 = d; let f22 = d; let f23 = d
  let f24 = d; let f25 = d; let f26 = d; let f27 = d; let f28 = d; let f29 = d; let f30 = d; let f31 = d; let f32 = d; let f33 = d; let f34 = d; let f35 = d
  let f36 = d; let f37 = d; let f38 = d; let f39 = d; let f40 = d; let f41 = d; let f42 = d; let f43 = d; let f44 = d; let f45 = d; let f46 = d; let f47 = d
  let f48 = d; let f49 = d; let f50 = d; let f51 = d; let f52 = d; let f53 = d; let f54 = d; let f55 = d; let f56 = d; let f57 = d; let f58 = d; let f59 = d
  let f60 = d; let f61 = d; let f62 = d; let f63 = d; let f64 = d; let f65 = d; let f66 = d; let f67 = d; let f68 = d; let f69 = d; let f70 = d; let f71 = d
  let f72 = d; let f73 = d; let f74 = d; let f75 = d; let f76 = d; let f77 = d; let f78 = d; let f79 = d
  let sum k =
    let ints = c0 + c1 + c2 + c3 + c4 + c5 + c6 + c7 + c8 + c9 + c10 + c11 + c12 + c13 + c14 + c15 + c16 + c17 + c18 + c19 +
      c20 + c21 + c22 + c23 + c24 + c25 + c26 + c27 + c28 + c29 + c30 + c31 + c32 + c33 + c34 + c35 + c36 + c37 + c38 + c39 +
      c40 + c41 + c42 + c43 + c44 + c45 + c46 + c47 + c48 + c49 + c50 + c51 + c52 + c53 + c54 + c55 + c56 + c57 + c58 + c59 +
      c60 + c61 + c62 + c63 + c64 + c65 + c66 + c67 + c68 + c69 + c70 + c71 + c72 + c73 + c74 + c75 + c76 + c77 + c78 + c79 +
      c80
    let floats = f0 + f1 + f2 + f3 + f4 + f5 + f6 + f7 + f8 + f9 + f10 + f11 + f12 + f13 + f14 + f15 + f16 + f17 + f18 + f19 +
      f20 + f21 + f22 + f23 + f24 + f25 + f26 + f27 + f28 + f29 + f30 + f31 + f32 + f33 + f34 + f35 + f36 + f37 + f38 + f39 +
      f40 + f41 + f42 + f43 + f44 + f45 + f46 + f47 + f48 + f49 + f50 + f51 + f52 + f53 + f54 + f55 + f56 + f57 + f58 + f59 +
      f60 + f61 + f62 + f63 + f64 + f65 + f66 + f67 + f68 + f69 + f70 + f71 + f72 + f73 + f74 + f75 + f76 + f77 + f78 + f79
    if k == 0 then Float.of_int ints + floats else sum (k - 1) + Float.of_int k
  let t = Async.start (fn () -> sum 500)
  let u = Async.start (fn () -> sum 300)
  println (show (sum 400))
  println (show (Async.await t))
  println (show (Async.await u))
  println (show (sum 0))

main : Unit -> <IO, Panic, Async> Unit
main () = body 2 0.5
