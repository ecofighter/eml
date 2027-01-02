-- 何も決めなかった領域は空の領域である。Arenaのない関数、parの子、withinの中のどこでも、セルのない呼び出しが動く
-- (docs/spec/types.mdの「推論」)
import std.List
import std.Arena as Arena
import std.Par
import std.Arena (Arena, Heap, Ref, Region, NewArena (..), within, finish, ref, get)
go : Int -> Option (Ref h Int) -> <Heap h, Panic> Int
go n r = match r with
  | None -> n
  | Some c -> if n == 0 then get c else go (n - 1) r
total : List (Ref h Int) -> Int -> <Heap h, Panic> Int
total cells acc = match cells with
  | [] -> acc
  | r :: rest -> total rest (acc + get r)

-- 領域を持たない関数のrowにも、空の領域の`Heap`は要らない
plain : Unit -> <Panic> Int
plain () = go 5 None + total [] 1
forked : Unit -> <Panic> (Int, Int)
forked () = Par.par (fn () -> go 1 None) (fn () -> total [] 2)
one : List (Ref h Int) -> (Unit -> <Heap h, Panic> Int) -> Int
one cells f = 7
eq : Ref h Int -> (Unit -> <Heap h, Panic | e> Int) -> (Unit -> <Heap h, Panic | e> Int) -> Int
eq r f g = 9
-- 伸びるrowは、別の領域のラベルを並べて持つ
same : a -> a -> Unit
same x y = ()
-- 領域を後の引数が決める。先の関数のrowは、その領域を二重に外へ出さない
late : (Region h -> <Heap h | e> Int) -> Arena h -> <e> Int
late f a = finish a f
two : (Unit -> <Heap h, Heap k, Panic> Int) -> Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
two f c d = f () * 10 + get c - get d
readAfter : (Unit -> <Heap h | e> Int) -> Ref h Int -> <Heap h, Panic | e> Int
readAfter g r = g () + get r
-- `h`は、関数の使う2つの領域からではなく、後の引数から決まる
second : Ref a Int -> (Unit -> <Heap a, Heap b> Int) -> Ref b Int -> <Heap a, Heap b, Panic> Int
second _ g r = readAfter g r
data Box a = | Box { v : Option a, w : Int }
-- 空の領域のセルも持ち主もないので、それを受け取る所は動かない
dead : Unit -> <Panic> Int
dead () =
  let make = fn g -> get (ref g 1)
  match None with
    | Some a -> finish a (fn _ -> 1)
    | None -> List.length (List.map get [])

effect Act x where
  act : (Unit -> <Heap x> Int) -> Int
-- `handle`だけが作る領域は、操作を1度も起こさないときと、起こす関数が領域を使わないときに空になる
neverActs : Unit -> Int
neverActs () = handle 1 with
  | fn act f -> f ()
unusedAct : Unit -> Int
unusedAct () = handle act (fn () -> 1) with
  | fn act f -> 2
pureAct : Unit -> <Panic> Int
pureAct () = handle act (fn () -> 1) with
  | fn act f -> f ()
sumPair : (Ref h Int, Int) -> <Heap h, Panic> Int
sumPair (r, k) = get r + k
-- 型の決まらない`None`から取り出したセルの操作は動かない
deadReads : Int -> <Panic> (Int, Int, Int)
deadReads n =
  let none = None
  let one = match none with
    | Some r -> get r + n
    | None -> n
  let none = None
  let two = match none with
    | Some r -> total [r] 0
    | None -> n
  let none = None
  let three = match none with
    | Some r -> sumPair (r, n)
    | None -> n
  (one, two, three)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (plain (), forked ()))
  let New a = Arena.new ()
  let New b = Arena.new ()
  let (c, a) = within a (fn r -> ref r 3)
  let n = finish b (fn rb ->
    let d = ref rb 4
    let inside = go 5 None + total [] 0
    let f = fn () -> go 1 None
    let g = fn () -> get d
    let () = same f g
    inside + f () + g () + eq d f (fn () -> get d) + one [] (fn () -> total [] 0))
  println (show n)
  println (show (late (fn _ -> get c) a))
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra -> finish b (fn rb ->
    let c = ref ra 5
    let d = ref rb 2
    two (fn () -> get d + get c) c d + second c (fn () -> get c) d))))
  let b = Box { v = None, w = 8 }
  let read = match b.v with
    | Some q -> get q
    | None -> 0
  println (show (read + b.w))
  println (show (dead ()))
  println (show (neverActs (), unusedAct (), pureAct ()))
  println (show (deadReads 3))
