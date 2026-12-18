-- 名前の解決までを逐次に走らせ、関数の検査と印刷を塊ごとに`par`の子で走らせる (docs/implementation/benchmarks.mdの「小さなコンパイラ」)。
-- 塊の結果は添字の順に結ぶので、出力も診断も塊の大きさとworkerの数によらず基と同じになる
import std.Array
import std.List
import std.Par
import Syntax (Diag, Item)
import Driver (Out(..), front, check)
import Solve
import Pretty

pub compile_par_chunked : Int -> String -> <Panic> Result (List Diag) Out
compile_par_chunked size src =
  match front src with
    | Err ds -> Err ds
    | Ok (items, decls) ->
      match chunks size (Array.length decls) (Nil, 0) (fn lo hi -> check Solve.solve decls lo hi) join_checks with
        | (Nil, tvars) -> Ok (Out (printed size items) (Array.length items) tvars)
        | (ds, _) -> Err ds

pub compile_par : String -> <Panic> Result (List Diag) Out
compile_par = compile_par_chunked 64

join_checks : (List Diag, Int) -> (List Diag, Int) -> <Panic> (List Diag, Int)
join_checks a b =
  match (a, b) with
    | ((ds, s), (es, t)) -> (List.append ds es, s + t)

-- `Pretty.items`は最後に改行を足さないので、塊の文字列を空行でつなげば`Pretty.program`と同じ文になる
printed : Int -> Array Item -> <Panic> String
printed size items =
  let n = Array.length items
  if n == 0 then "" else chunks size n "" (fn lo hi -> Pretty.items items lo hi) (fn a b -> a ++ "\n\n" ++ b) ++ "\n"

-- `0`から`n`の前までを`size`個ずつの塊に切り、塊ごとに`leaf lo hi`を子で計算して、隣り合う結果を左から`join`で結ぶ。
-- `Par.map`は粒度の1024個以下を逐次に回すので (docs/spec/stdlib.mdの「`std.Par`」)、粒度1の`reduce_range_grain`で塊を1つずつ子にする
chunks : Int -> Int -> a -> (Int -> Int -> <Panic> a) -> (a -> a -> <Panic> a) -> <Panic> a
chunks size n unit leaf join =
  let count = (n + size - 1) / size
  Par.reduce_range_grain 1 join unit 0 count (fn k -> leaf (k * size) (if (k + 1) * size < n then (k + 1) * size else n))
