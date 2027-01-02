-- 決まらない領域は空で、そのラベルは何も許さない。触る領域は、横のrow変数に入る (docs/spec/types.mdの「推論」)
import std.Arena as Arena
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

one : Option (Ref x Int) -> (Unit -> <Heap x | e> Int) -> <Heap x | e> Int
one _ f = f ()

viaNone : Ref h Int -> <Heap h, Panic> Int
viaNone r = one None (fn () -> get r + 1)

data Act h <e> = Act (Unit -> <Heap h | e> Int)

go : Act h <e> -> <Heap h | e> Int
go (Act f) = f ()

lift : (Unit -> <Heap x | e> Int) -> Act x <e>
lift f = Act f

lifted : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
lifted r s = go (lift (fn () -> get r + get s))

-- `keep`の結果の関数は、`x`のほかの領域に触る
keep : Option (Ref x Int) -> (Unit -> <Heap x | e> Int) -> <Heap x | e> (Unit -> <e> Int)
keep _ f =
  let n = f ()
  fn () -> n

kept : Ref h Int -> <Heap h> Int
kept r = keep None (fn () -> get r) ()

effect Ask a where
  ask : Unit -> a

quiet : (Unit -> <Heap x, Ask (Option (Ref x Int)) | e> Int) -> (Unit -> <e> Int)
quiet _ = fn () -> 40

asks : Ref h Int -> Unit -> <Heap h, Ask (Option (Ref h Int))> Int
asks r () = match ask () with
  | Some s -> get s
  | None -> get r

-- `x`を決める`Ask`は、`apply`の引数のrow変数を通って最後に届く。領域のラベルは、その後で流れるので、`e`には入らない
late : Ref h Int -> Int
late r =
  let apply f =
    let g = quiet (fn () -> f ())
    g ()
  apply (asks r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ga -> finish b (fn gb ->
    let r = ref ga 1
    let s = ref gb 2
    (viaNone r, lifted r s, kept r, late r)))))
