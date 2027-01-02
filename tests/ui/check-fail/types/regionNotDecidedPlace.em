-- E2027は、利用者の書いた呼び出し`each`と、その宣言の引数を指す。ラムダの中の`get`も同じ領域を持つが、`get`と標準モジュールの
-- 宣言は指さない (docs/implementation/diagnostics.mdのE2027)
import std.Arena (Ref, Heap, get)

each : (Ref h Int -> <Heap h, Panic> Int) -> List (Ref h Int) -> <Heap h, Panic> Int
each f cs = match cs with
  | [] -> 0
  | c :: t -> f c + each f t

top : Ref h Int -> <Heap h, Panic> Int
top r = each (fn c -> get c + get r) []

-- 領域を隠すコンストラクタも、ラムダの中の`get`より先に指す
data Reader = forall k. Reader (Ref k Int -> <Heap k, Panic> Int)

hidden : Ref h Int -> <Heap h, Panic> Int
hidden r = match Reader (fn c -> get c + get r) with
  | Reader _ -> get r

-- 1つの領域に2つの領域が足りない。どの型を書いても直らないので、helpを付けない
one : Option (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
one _ f = f ()

twoForOne : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
twoForOne r s = one None (fn () -> get r + get s)

-- どちらの領域がどちらの引数のものかは、2つのラムダを合わせて見ないと決まらない
pair : Option (Ref x Int) -> Option (Ref y Int) -> (Unit -> <Heap x, Heap y, Panic> Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Heap y, Panic> Int
pair _ _ f g = f () + g ()

crossed : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
crossed r s = pair None None (fn () -> get s) (fn () -> get r)

-- instanceのメソッドの本体には、クラスのシグネチャの領域の名前を書けない
class Peek t where
  peek : t -> Ref q Int -> <Heap q, Panic> Int

instance Peek Int where
  peek _ r = one None (fn () -> get r)

main : Unit -> <IO> Unit
main () = println "x"
