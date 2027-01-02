-- ローカル関数の引数のセルの領域は、本体を読み終えてから決まる。どの領域かは、呼び出しの引数の型が決める
import std.Arena (NewArena (..), Ref, new, finish, ref, get, set, swap, within)
import std.List

-- 書いてから呼ぶまでの間に、外の領域のセルだけに触れている
captured : Unit -> <Panic> Int
captured () =
  let New a = new ()
  let New b = new ()
  let (c, a) = within a (fn r -> ref r 1)
  let (d, b) = within b (fn r -> ref r 20)
  let add x = set c (get c + get x)
  finish a (fn _ -> finish b (fn _ ->
    add d
    add d
    get c))

-- 内側の領域のセルを、外側の領域のセルに足す
loop : Unit -> <Panic> Int
loop () =
  let New a = new ()
  let New b = new ()
  finish a (fn ra -> finish b (fn rb ->
    let c = ref ra 0
    let cells = List.map (ref rb) [1, 2, 3]
    let go xs = match xs with
      | [] -> ()
      | y :: r ->
        set c (get c + get y)
        go r
    go cells
    get c))

-- 2つの引数の領域がどちらも決まっていない。引数を入れ替えると、領域も入れ替わる
copy : Unit -> (Int, Int)
copy () =
  let New a = new ()
  let New b = new ()
  finish a (fn ra -> finish b (fn rb ->
    let cp x y = set x (get y)
    let c = ref ra 1
    let d = ref rb 2
    cp c d
    (get c, get d)))

-- その場で当てるラムダと、別のローカル関数を通した呼び出し
through : Unit -> <Panic> Int
through () =
  let New a = new ()
  let New b = new ()
  finish a (fn ra -> finish b (fn rb ->
    let c = ref ra 1
    let d = ref rb 2
    let read x = get x
    let sum x y = read y + get x
    let first = (fn x y -> get x * 10 + get y) c d
    first * 100 + sum c c + sum c c))

-- 外の範囲で作った関数を、後で開いた領域と前からある領域の中で呼ぶ
outside : Unit -> <Panic> Int
outside () =
  let New a = new ()
  let (c, a) = within a (fn r -> ref r 5)
  let read x = get x + get c
  let New b = new ()
  finish a (fn _ -> finish b (fn rb -> read c + get (ref rb 1)))

main : Unit -> <IO, Panic> Unit
main () =
  println (show (captured (), loop (), copy ()))
  println (show (through (), outside ()))
