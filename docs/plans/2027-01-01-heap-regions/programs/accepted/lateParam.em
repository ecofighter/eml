-- 値の型の後に、ふつうのエフェクトの型引数がrow変数を通って領域を決める (docs/spec/types.mdの「推論」)
import std.Arena as Arena
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

effect Ask a where
  ask : Unit -> a

-- `e`は、`x`の足りない分を受け取る。結果の関数は`e`だけを行い、`x`を名指さない
split : (Unit -> <Heap x, Ask (Option (Ref x Int)) | e> Int) -> (Unit -> <e> Int)
split _ = fn () -> 0

pass : (Unit -> <e> Int) -> (Unit -> <e> Int)
pass f = f

asks : Ref h Int -> Unit -> <Heap h, Ask (Option (Ref h Int)), Panic> Int
asks r () = match ask () with
  | Some s -> get s + get r
  | None -> get r

top : Ref h Int -> <Panic> Int
top r =
  let apply f =
    let g = split (fn () -> f ())
    g ()
  apply (asks r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ga -> top (ref ga 1))))
