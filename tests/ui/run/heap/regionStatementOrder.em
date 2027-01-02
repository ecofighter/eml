-- 領域を決める文が、その領域を使う文の前にあっても後にあっても、同じように通る。rowを等しくしたときに末尾まで合わせると、
-- `Heap h`が`quiet`の`e`へ出て、エフェクトのない関数のrowに入らない (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

quiet : List (Ref h Int) -> (Unit -> <Heap h | e> Int) -> <e> Int
quiet cells f = 7

lazy : List (Ref x Int) -> Ref y Int -> Unit -> <Heap x, Heap y> Int
lazy cells r () = get r

wrap : List (Ref h Int) -> (Unit -> <e> Int) -> Unit -> <Heap h | e> Int
wrap cells f () = f ()

same : List (Ref h Int) -> Ref h Int -> Unit
same cells r = ()

useLabelAfter : Ref h Int -> Int
useLabelAfter r =
  let cells = []
  let n = quiet [r] (lazy cells r)
  let () = same cells r
  n

useLabelBefore : Ref h Int -> Int
useLabelBefore r =
  let cells = []
  let () = same cells r
  quiet [r] (lazy cells r)

useTailAfter : Ref h Int -> Int
useTailAfter r =
  let cells = []
  let n = quiet cells (wrap cells (fn () -> get r))
  let () = same cells r
  n

useTailBefore : Ref h Int -> Int
useTailBefore r =
  let cells = []
  let () = same cells r
  quiet cells (wrap cells (fn () -> get r))

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra ->
    let r = ref ra 1
    (useLabelAfter r, useLabelBefore r, useTailAfter r, useTailBefore r))))
