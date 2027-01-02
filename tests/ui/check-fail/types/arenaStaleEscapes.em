-- 閉じた領域のセルを読む関数を、次の周か、後の`match`へ運ぶ形を断る (E2024)。運ぶ型は、領域を名指す値を持つものと、row変数
-- だけを持つものの2通りで書く。`Heap h`のラベルだけで領域を名指すとE1070が先に出て、ここの検査を見ない
-- (docs/spec/types.mdの「範囲の外へ出る閉包」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

data RowSlot <e> = RowSlot (Option (Unit -> <Panic | e> Int))

data Slot h = Slot (Option (Ref h Int)) (Option (Unit -> <Heap h, Panic> Int))

putRow : (Unit -> <Panic | e> Int) -> RowSlot <e>
putRow f = RowSlot (Some f)

put : Ref h Int -> (Unit -> <Heap h, Panic> Int) -> Slot h
put r f = Slot (Some r) (Some f)

runRow : RowSlot <e> -> <Panic | e> Int
runRow (RowSlot o) = match o with
  | Some f -> f ()
  | None -> 0

run : Slot h -> <Heap h, Panic> Int
run (Slot _ o) = match o with
  | Some f -> f ()
  | None -> 0

keepRow : (Unit -> <Panic | e> Int) -> (Unit -> <Panic | e> Int)
keepRow f = f

keep : Ref x Int -> (Unit -> <Heap x, Panic | e> Int) -> (Unit -> <Heap x, Panic | e> Int)
keep _ f = f

tossRow : (Unit -> <e> Int) -> List (Unit -> <e> Int) -> List (Unit -> <e> Int)
tossRow f fs = f :: fs

toss : Ref x Int -> (Unit -> <Heap x> Int) -> List (Unit -> <Heap x> Int) -> List (Unit -> <Heap x> Int)
toss _ f fs = f :: fs

-- 前の周の領域のセルを読む関数を、`data`で次の周へ渡す
rowInData : Unit -> <Panic> Int
rowInData () =
  let go prev n =
    let New a = Arena.new ()
    let (old, next) = finish a (fn rg ->
      let r = ref rg (n * 1111)
      let old = runRow prev
      (old, putRow (fn () -> get r)))
    if n == 0 then old else go next (n - 1) + old
  go (RowSlot None) 3

valueInData : Unit -> <Panic> Int
valueInData () =
  let go prev n =
    let New a = Arena.new ()
    let (old, next) = finish a (fn rg ->
      let r = ref rg (n * 1111)
      let old = run prev
      (old, put r (fn () -> get r)))
    if n == 0 then old else go next (n - 1) + old
  go (Slot None None) 3

-- 関数のまま次の周へ渡す
rowInFunction : Unit -> <Panic> Int
rowInFunction () =
  let go prev n =
    let New a = Arena.new ()
    let (old, next) = finish a (fn rg ->
      let r = ref rg (n * 1111)
      let old = prev ()
      (old, keepRow (fn () -> get r)))
    if n == 0 then old else go next (n - 1) + old
  go (keepRow (fn () -> 0)) 3

valueInFunction : Unit -> <Panic> Int
valueInFunction () =
  let go prev n =
    let New a = Arena.new ()
    let (old, next) = finish a (fn rg ->
      let r = ref rg (n * 1111)
      let old = prev ()
      (old, keep r (fn () -> get r)))
    if n == 0 then old else go next (n - 1) + old
  go (fn () -> 0) 3

-- 閉じた内側の領域のセルを、開いたままの外側の領域の中で読む
rowInList : Unit -> Int
rowInList () =
  let New b = Arena.new ()
  finish b (fn _ ->
    let New a = Arena.new ()
    let fs = finish a (fn ra -> let r = ref ra 5 in tossRow (fn () -> get r) [])
    match fs with
      | f :: _ -> f ()
      | [] -> 0)

valueInList : Unit -> Int
valueInList () =
  let New b = Arena.new ()
  finish b (fn _ ->
    let New a = Arena.new ()
    let fs = finish a (fn ra -> let r = ref ra 5 in toss r (fn () -> get r) [])
    match fs with
      | f :: _ -> f ()
      | [] -> 0)

main : Unit -> <IO, Panic> Unit
main () = println (show (rowInData () + valueInData () + rowInFunction () + valueInFunction () + rowInList () + valueInList ()))
