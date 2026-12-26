-- 160個を超える変数を捕まえるローカル関数は、変数を1つの環境に入れて受け渡す。整数、小数、文字列、構造体、リスト、
-- `Bool`、関数の値を捕まえる関数を、直接呼び、値として渡し、自分と組の相手から呼び、ほかのローカル関数とラムダと節と
-- ガードから呼ぶ (docs/spec/core-ir.mdの「ローカル関数の持ち上げ」)。
import std.Float
import std.List
import std.String

effect Ask where
  ask : Int -> Int

twice : (Int -> <Panic> Int) -> <Panic> Int
twice g = g 1 + g 2

calls : Int -> <Panic> Int
calls b =
  let c0 = b; let c1 = b; let c2 = b; let c3 = b; let c4 = b; let c5 = b; let c6 = b; let c7 = b; let c8 = b; let c9 = b; let c10 = b; let c11 = b
  let c12 = b; let c13 = b; let c14 = b; let c15 = b; let c16 = b; let c17 = b; let c18 = b; let c19 = b; let c20 = b; let c21 = b; let c22 = b; let c23 = b
  let c24 = b; let c25 = b; let c26 = b; let c27 = b; let c28 = b; let c29 = b; let c30 = b; let c31 = b; let c32 = b; let c33 = b; let c34 = b; let c35 = b
  let c36 = b; let c37 = b; let c38 = b; let c39 = b; let c40 = b; let c41 = b; let c42 = b; let c43 = b; let c44 = b; let c45 = b; let c46 = b; let c47 = b
  let c48 = b; let c49 = b; let c50 = b; let c51 = b; let c52 = b; let c53 = b; let c54 = b; let c55 = b; let c56 = b; let c57 = b; let c58 = b; let c59 = b
  let c60 = b; let c61 = b; let c62 = b; let c63 = b; let c64 = b; let c65 = b; let c66 = b; let c67 = b; let c68 = b; let c69 = b; let c70 = b; let c71 = b
  let c72 = b; let c73 = b; let c74 = b; let c75 = b; let c76 = b; let c77 = b; let c78 = b; let c79 = b; let c80 = b; let c81 = b; let c82 = b; let c83 = b
  let c84 = b; let c85 = b; let c86 = b; let c87 = b; let c88 = b; let c89 = b; let c90 = b; let c91 = b; let c92 = b; let c93 = b; let c94 = b; let c95 = b
  let c96 = b; let c97 = b; let c98 = b; let c99 = b; let c100 = b; let c101 = b; let c102 = b; let c103 = b; let c104 = b; let c105 = b; let c106 = b; let c107 = b
  let c108 = b; let c109 = b; let c110 = b; let c111 = b; let c112 = b; let c113 = b; let c114 = b; let c115 = b; let c116 = b; let c117 = b; let c118 = b; let c119 = b
  let c120 = b; let c121 = b; let c122 = b; let c123 = b; let c124 = b; let c125 = b; let c126 = b; let c127 = b; let c128 = b; let c129 = b; let c130 = b; let c131 = b
  let c132 = b; let c133 = b; let c134 = b; let c135 = b; let c136 = b; let c137 = b; let c138 = b; let c139 = b; let c140 = b; let c141 = b; let c142 = b; let c143 = b
  let c144 = b; let c145 = b; let c146 = b; let c147 = b; let c148 = b; let c149 = b; let c150 = b; let c151 = b; let c152 = b; let c153 = b; let c154 = b
  let f = Float.of_int b; let s = "s" ++ show b; let p = (b, b * 2); let xs = [b, 1]; let t = b == 3; let h = fn z -> z + b
  let g x =
    let (u, v) = p
    let n = Float.truncate (f * 2.0) + String.byte_length s + u - v + List.length xs + (if t then 1 else 0) + h x
    n + c0 + c1 + c2 + c3 + c4 + c5 + c6 + c7 + c8 + c9 + c10 + c11 + c12 + c13 + c14 + c15 + c16 + c17 + c18 + c19 +
      c20 + c21 + c22 + c23 + c24 + c25 + c26 + c27 + c28 + c29 + c30 + c31 + c32 + c33 + c34 + c35 + c36 + c37 + c38 + c39 +
      c40 + c41 + c42 + c43 + c44 + c45 + c46 + c47 + c48 + c49 + c50 + c51 + c52 + c53 + c54 + c55 + c56 + c57 + c58 + c59 +
      c60 + c61 + c62 + c63 + c64 + c65 + c66 + c67 + c68 + c69 + c70 + c71 + c72 + c73 + c74 + c75 + c76 + c77 + c78 + c79 +
      c80 + c81 + c82 + c83 + c84 + c85 + c86 + c87 + c88 + c89 + c90 + c91 + c92 + c93 + c94 + c95 + c96 + c97 + c98 + c99 +
      c100 + c101 + c102 + c103 + c104 + c105 + c106 + c107 + c108 + c109 + c110 + c111 + c112 + c113 + c114 + c115 + c116 + c117 + c118 + c119 +
      c120 + c121 + c122 + c123 + c124 + c125 + c126 + c127 + c128 + c129 + c130 + c131 + c132 + c133 + c134 + c135 + c136 + c137 + c138 + c139 +
      c140 + c141 + c142 + c143 + c144 + c145 + c146 + c147 + c148 + c149 + c150 + c151 + c152 + c153 + c154
  let nested x = if x == 0 then g 0 else nested (x - 1) + g x
  let lambda = fn y -> g (y + 1)
  let guarded = match b with
    | k when g k > 0 -> k
    | _ -> 0
  g 1 + twice g + twice (fn y -> g y - 1) + nested 2 + lambda 1 + guarded

recursive : Int -> <Panic> (Int, List String)
recursive b =
  let c0 = b; let c1 = b; let c2 = b; let c3 = b; let c4 = b; let c5 = b; let c6 = b; let c7 = b; let c8 = b; let c9 = b; let c10 = b; let c11 = b
  let c12 = b; let c13 = b; let c14 = b; let c15 = b; let c16 = b; let c17 = b; let c18 = b; let c19 = b; let c20 = b; let c21 = b; let c22 = b; let c23 = b
  let c24 = b; let c25 = b; let c26 = b; let c27 = b; let c28 = b; let c29 = b; let c30 = b; let c31 = b; let c32 = b; let c33 = b; let c34 = b; let c35 = b
  let c36 = b; let c37 = b; let c38 = b; let c39 = b; let c40 = b; let c41 = b; let c42 = b; let c43 = b; let c44 = b; let c45 = b; let c46 = b; let c47 = b
  let c48 = b; let c49 = b; let c50 = b; let c51 = b; let c52 = b; let c53 = b; let c54 = b; let c55 = b; let c56 = b; let c57 = b; let c58 = b; let c59 = b
  let c60 = b; let c61 = b; let c62 = b; let c63 = b; let c64 = b; let c65 = b; let c66 = b; let c67 = b; let c68 = b; let c69 = b; let c70 = b; let c71 = b
  let c72 = b; let c73 = b; let c74 = b; let c75 = b; let c76 = b; let c77 = b; let c78 = b; let c79 = b; let c80 = b; let c81 = b; let c82 = b; let c83 = b
  let c84 = b; let c85 = b; let c86 = b; let c87 = b; let c88 = b; let c89 = b; let c90 = b; let c91 = b; let c92 = b; let c93 = b; let c94 = b; let c95 = b
  let c96 = b; let c97 = b; let c98 = b; let c99 = b; let c100 = b; let c101 = b; let c102 = b; let c103 = b; let c104 = b; let c105 = b; let c106 = b; let c107 = b
  let c108 = b; let c109 = b; let c110 = b; let c111 = b; let c112 = b; let c113 = b; let c114 = b; let c115 = b; let c116 = b; let c117 = b; let c118 = b; let c119 = b
  let c120 = b; let c121 = b; let c122 = b; let c123 = b; let c124 = b; let c125 = b; let c126 = b; let c127 = b; let c128 = b; let c129 = b; let c130 = b; let c131 = b
  let c132 = b; let c133 = b; let c134 = b; let c135 = b; let c136 = b; let c137 = b; let c138 = b; let c139 = b; let c140 = b; let c141 = b; let c142 = b; let c143 = b
  let c144 = b; let c145 = b; let c146 = b; let c147 = b; let c148 = b; let c149 = b; let c150 = b; let c151 = b; let c152 = b; let c153 = b; let c154 = b
  let d0 = b; let d1 = b; let d2 = b; let d3 = b; let d4 = b; let s = "s" ++ show b
  let go k acc =
    if k == 0 then (List.length acc, acc)
    else
      let sum = d0 + d1 + d2 + d3 + d4 + c0 + c1 + c2 + c3 + c4 + c5 + c6 + c7 + c8 + c9 + c10 + c11 + c12 + c13 + c14 + c15 + c16 + c17 + c18 + c19 +
        c20 + c21 + c22 + c23 + c24 + c25 + c26 + c27 + c28 + c29 + c30 + c31 + c32 + c33 + c34 + c35 + c36 + c37 + c38 + c39 +
        c40 + c41 + c42 + c43 + c44 + c45 + c46 + c47 + c48 + c49 + c50 + c51 + c52 + c53 + c54 + c55 + c56 + c57 + c58 + c59 +
        c60 + c61 + c62 + c63 + c64 + c65 + c66 + c67 + c68 + c69 + c70 + c71 + c72 + c73 + c74 + c75 + c76 + c77 + c78 + c79 +
        c80 + c81 + c82 + c83 + c84 + c85 + c86 + c87 + c88 + c89 + c90 + c91 + c92 + c93 + c94 + c95 + c96 + c97 + c98 + c99 +
        c100 + c101 + c102 + c103 + c104 + c105 + c106 + c107 + c108 + c109 + c110 + c111 + c112 + c113 + c114 + c115 + c116 + c117 + c118 + c119 +
        c120 + c121 + c122 + c123 + c124 + c125 + c126 + c127 + c128 + c129 + c130 + c131 + c132 + c133 + c134 + c135 + c136 + c137 + c138 + c139 +
        c140 + c141 + c142 + c143 + c144 + c145 + c146 + c147 + c148 + c149 + c150 + c151 + c152 + c153 + c154
      go (k - 1) ((show (sum + k) ++ s) :: acc)
  go 3 []

mutual : Int -> <Panic> Int
mutual b =
  let c0 = b; let c1 = b; let c2 = b; let c3 = b; let c4 = b; let c5 = b; let c6 = b; let c7 = b; let c8 = b; let c9 = b; let c10 = b; let c11 = b
  let c12 = b; let c13 = b; let c14 = b; let c15 = b; let c16 = b; let c17 = b; let c18 = b; let c19 = b; let c20 = b; let c21 = b; let c22 = b; let c23 = b
  let c24 = b; let c25 = b; let c26 = b; let c27 = b; let c28 = b; let c29 = b; let c30 = b; let c31 = b; let c32 = b; let c33 = b; let c34 = b; let c35 = b
  let c36 = b; let c37 = b; let c38 = b; let c39 = b; let c40 = b; let c41 = b; let c42 = b; let c43 = b; let c44 = b; let c45 = b; let c46 = b; let c47 = b
  let c48 = b; let c49 = b; let c50 = b; let c51 = b; let c52 = b; let c53 = b; let c54 = b; let c55 = b; let c56 = b; let c57 = b; let c58 = b; let c59 = b
  let c60 = b; let c61 = b; let c62 = b; let c63 = b; let c64 = b; let c65 = b; let c66 = b; let c67 = b; let c68 = b; let c69 = b; let c70 = b; let c71 = b
  let c72 = b; let c73 = b; let c74 = b; let c75 = b; let c76 = b; let c77 = b; let c78 = b; let c79 = b; let c80 = b; let c81 = b; let c82 = b; let c83 = b
  let c84 = b; let c85 = b; let c86 = b; let c87 = b; let c88 = b; let c89 = b; let c90 = b; let c91 = b; let c92 = b; let c93 = b; let c94 = b; let c95 = b
  let c96 = b; let c97 = b; let c98 = b; let c99 = b; let c100 = b; let c101 = b; let c102 = b; let c103 = b; let c104 = b; let c105 = b; let c106 = b; let c107 = b
  let c108 = b; let c109 = b; let c110 = b; let c111 = b; let c112 = b; let c113 = b; let c114 = b; let c115 = b; let c116 = b; let c117 = b; let c118 = b; let c119 = b
  let c120 = b; let c121 = b; let c122 = b; let c123 = b; let c124 = b; let c125 = b; let c126 = b; let c127 = b; let c128 = b; let c129 = b; let c130 = b; let c131 = b
  let c132 = b; let c133 = b; let c134 = b; let c135 = b; let c136 = b; let c137 = b; let c138 = b; let c139 = b; let c140 = b; let c141 = b; let c142 = b; let c143 = b
  let c144 = b; let c145 = b; let c146 = b; let c147 = b; let c148 = b; let c149 = b; let c150 = b; let c151 = b; let c152 = b; let c153 = b; let c154 = b
  let d0 = b; let d1 = b; let d2 = b; let d3 = b; let d4 = b; let f = Float.of_int b
  let even k =
    if k == 0 then d0 + Float.truncate f
    else c0 + c1 + c2 + c3 + c4 + c5 + c6 + c7 + c8 + c9 + c10 + c11 + c12 + c13 + c14 + c15 + c16 + c17 + c18 + c19 +
        c20 + c21 + c22 + c23 + c24 + c25 + c26 + c27 + c28 + c29 + c30 + c31 + c32 + c33 + c34 + c35 + c36 + c37 + c38 + c39 +
        c40 + c41 + c42 + c43 + c44 + c45 + c46 + c47 + c48 + c49 + c50 + c51 + c52 + c53 + c54 + c55 + c56 + c57 + c58 + c59 +
        c60 + c61 + c62 + c63 + c64 + c65 + c66 + c67 + c68 + c69 + c70 + c71 + c72 + c73 + c74 + c75 + c76 + c77 + c78 + c79 + odd (k - 1)
  and odd k =
    if k == 0 then d1 + d2 + d3 + d4
    else c80 + c81 + c82 + c83 + c84 + c85 + c86 + c87 + c88 + c89 + c90 + c91 + c92 + c93 + c94 + c95 + c96 + c97 + c98 + c99 +
        c100 + c101 + c102 + c103 + c104 + c105 + c106 + c107 + c108 + c109 + c110 + c111 + c112 + c113 + c114 + c115 + c116 + c117 + c118 + c119 +
        c120 + c121 + c122 + c123 + c124 + c125 + c126 + c127 + c128 + c129 + c130 + c131 + c132 + c133 + c134 + c135 + c136 + c137 + c138 + c139 +
        c140 + c141 + c142 + c143 + c144 + c145 + c146 + c147 + c148 + c149 + c150 + c151 + c152 + c153 + c154 + even (k - 1)
  even 4 + odd 3 + twice even

effectful : Int -> <Panic> Int
effectful b =
  let c0 = b; let c1 = b; let c2 = b; let c3 = b; let c4 = b; let c5 = b; let c6 = b; let c7 = b; let c8 = b; let c9 = b; let c10 = b; let c11 = b
  let c12 = b; let c13 = b; let c14 = b; let c15 = b; let c16 = b; let c17 = b; let c18 = b; let c19 = b; let c20 = b; let c21 = b; let c22 = b; let c23 = b
  let c24 = b; let c25 = b; let c26 = b; let c27 = b; let c28 = b; let c29 = b; let c30 = b; let c31 = b; let c32 = b; let c33 = b; let c34 = b; let c35 = b
  let c36 = b; let c37 = b; let c38 = b; let c39 = b; let c40 = b; let c41 = b; let c42 = b; let c43 = b; let c44 = b; let c45 = b; let c46 = b; let c47 = b
  let c48 = b; let c49 = b; let c50 = b; let c51 = b; let c52 = b; let c53 = b; let c54 = b; let c55 = b; let c56 = b; let c57 = b; let c58 = b; let c59 = b
  let c60 = b; let c61 = b; let c62 = b; let c63 = b; let c64 = b; let c65 = b; let c66 = b; let c67 = b; let c68 = b; let c69 = b; let c70 = b; let c71 = b
  let c72 = b; let c73 = b; let c74 = b; let c75 = b; let c76 = b; let c77 = b; let c78 = b; let c79 = b; let c80 = b; let c81 = b; let c82 = b; let c83 = b
  let c84 = b; let c85 = b; let c86 = b; let c87 = b; let c88 = b; let c89 = b; let c90 = b; let c91 = b; let c92 = b; let c93 = b; let c94 = b; let c95 = b
  let c96 = b; let c97 = b; let c98 = b; let c99 = b; let c100 = b; let c101 = b; let c102 = b; let c103 = b; let c104 = b; let c105 = b; let c106 = b; let c107 = b
  let c108 = b; let c109 = b; let c110 = b; let c111 = b; let c112 = b; let c113 = b; let c114 = b; let c115 = b; let c116 = b; let c117 = b; let c118 = b; let c119 = b
  let c120 = b; let c121 = b; let c122 = b; let c123 = b; let c124 = b; let c125 = b; let c126 = b; let c127 = b; let c128 = b; let c129 = b; let c130 = b; let c131 = b
  let c132 = b; let c133 = b; let c134 = b; let c135 = b; let c136 = b; let c137 = b; let c138 = b; let c139 = b; let c140 = b; let c141 = b; let c142 = b; let c143 = b
  let c144 = b; let c145 = b; let c146 = b; let c147 = b; let c148 = b; let c149 = b; let c150 = b; let c151 = b; let c152 = b; let c153 = b; let c154 = b
  let d0 = b; let d1 = b; let d2 = b; let d3 = b; let d4 = b; let d5 = b
  let g x =
    let a = ask x
    a + d0 + d1 + d2 + d3 + d4 + d5 + c0 + c1 + c2 + c3 + c4 + c5 + c6 + c7 + c8 + c9 + c10 + c11 + c12 + c13 + c14 + c15 + c16 + c17 + c18 + c19 +
      c20 + c21 + c22 + c23 + c24 + c25 + c26 + c27 + c28 + c29 + c30 + c31 + c32 + c33 + c34 + c35 + c36 + c37 + c38 + c39 +
      c40 + c41 + c42 + c43 + c44 + c45 + c46 + c47 + c48 + c49 + c50 + c51 + c52 + c53 + c54 + c55 + c56 + c57 + c58 + c59 +
      c60 + c61 + c62 + c63 + c64 + c65 + c66 + c67 + c68 + c69 + c70 + c71 + c72 + c73 + c74 + c75 + c76 + c77 + c78 + c79 +
      c80 + c81 + c82 + c83 + c84 + c85 + c86 + c87 + c88 + c89 + c90 + c91 + c92 + c93 + c94 + c95 + c96 + c97 + c98 + c99 +
      c100 + c101 + c102 + c103 + c104 + c105 + c106 + c107 + c108 + c109 + c110 + c111 + c112 + c113 + c114 + c115 + c116 + c117 + c118 + c119 +
      c120 + c121 + c122 + c123 + c124 + c125 + c126 + c127 + c128 + c129 + c130 + c131 + c132 + c133 + c134 + c135 + c136 + c137 + c138 + c139 +
      c140 + c141 + c142 + c143 + c144 + c145 + c146 + c147 + c148 + c149 + c150 + c151 + c152 + c153 + c154
  handle g 1 + g 2 with
    | ctl ask q k -> k (q + d0) + 1

main : Unit -> <IO, Panic> Unit
main () =
  println (show (calls 3))
  println (show (recursive 3))
  println (show (mutual 3))
  println (show (effectful 3))
