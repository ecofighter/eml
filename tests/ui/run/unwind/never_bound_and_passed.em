-- 戻らない呼び出し (`panic`と`Fail.fail`) の束縛を、束縛と違う表し方の位置へ渡す。使いには制御が届かないが、
-- `Int`、`Float`、構造体の束縛は、一様な引数、`tobj`のフィールド、末尾の呼び出しの引数、一様な結果へ、ほかの値と
-- 同じ変換を通って渡る (docs/spec/lir.mdの「`never` の操作」)。
import std.Fail (Fail, fail)
import std.List

data Vec = | Vec Float Float

int_panic : (Int -> <Panic> Int) -> <Panic> Int
int_panic f =
  let v : Int = panic "int"
  f v + 1

struct_panic : (Vec -> <Panic> Int) -> <Panic> Int
struct_panic f =
  let v : Vec = panic "struct"
  f v + 1

float_fail : (Float -> <Fail String> Int) -> <Fail String> Int
float_fail f =
  let v : Float = fail "float"
  if f v > 0 then 1 else 0

struct_fail : (Vec -> <Fail String> Int) -> <Fail String> List Vec
struct_fail f =
  let v : Vec = fail "struct"
  keep (f v) [v, v]

keep : Int -> List Vec -> List Vec
keep n vs = if n > 0 then vs else []

-- 束縛を渡す呼び出しが末尾にある
tail_fail : (Float -> <Fail String> Float) -> <Fail String> Float
tail_fail f =
  let v : Float = fail "tail"
  f v

-- 関数の値の一様な結果として返す
returned : Int -> (Int -> <Fail String> Float)
returned n =
  if n > 5 then (fn k -> let v : Float = fail (show k) in v) else (fn k -> 1.5)

pick : Int -> (a -> <e> Int)
pick n = if n > 5 then (fn _ -> 1) else (fn _ -> 2)

pick_float : Int -> (Float -> <e> Float)
pick_float n = if n > 5 then (fn x -> x) else (fn _ -> 2.0)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (try_panic (fn () -> int_panic (pick 3))))
  println (show (try_panic (fn () -> struct_panic (pick 7))))
  println (show (Fail.to_result (fn () -> float_fail (pick 3))))
  println (show (Fail.to_result (fn () -> List.length (struct_fail (pick 7)))))
  println (show (Fail.to_result (fn () -> tail_fail (pick_float 3))))
  println (show (Fail.to_result (fn () -> returned 7 4)))
