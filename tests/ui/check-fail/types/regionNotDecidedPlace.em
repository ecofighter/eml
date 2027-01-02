-- E2027は、利用者の書いた呼び出し`each`と、その宣言の引数を指す。ラムダの中の`get`も同じ領域を持つが、`get`と標準モジュールの
-- 宣言は指さない (docs/implementation/diagnostics.mdのE2027)
import std.Arena (Ref, Heap, get)

each : (Ref h Int -> <Heap h, Panic> Int) -> List (Ref h Int) -> <Heap h, Panic> Int
each f cs = match cs with
  | [] -> 0
  | c :: t -> f c + each f t

top : Ref h Int -> <Heap h, Panic> Int
top r = each (fn c -> get c + get r) []

-- 隠した領域を名指すのが`get`だけなら、`get`の呼び出しを指す。標準モジュールの中は指さない
data Reader = forall k. Reader (Ref k Int -> <Heap k, Panic> Int)

hidden : Ref h Int -> <Heap h, Panic> Int
hidden r = match Reader (fn c -> get c + get r) with
  | Reader _ -> get r

main : Unit -> <IO> Unit
main () = println "x"
