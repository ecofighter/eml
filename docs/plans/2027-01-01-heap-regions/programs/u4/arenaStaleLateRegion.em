-- 領域が、本体を読み終えてからrowだけを通して外の変数の型に届くときも、範囲の規則は同じである。通せば、次の周が閉じた
-- `Arena`のセルを読む (docs/spec/types.mdの「範囲の外へ出る閉包」)
import std.Arena (NewArena (..), Heap, Ref, finish, ref, get)

data Slot <e> = Slot (Option (Unit -> <Panic | e> Int))

put : (Unit -> <Panic | e> Int) -> Slot <e>
put f = Slot (Some f)

runSlot : Slot <e> -> <Panic | e> Int
runSlot (Slot o) = match o with
  | Some f -> f ()
  | None -> 0

keep : (Unit -> <Panic | e> Int) -> (Unit -> <Panic | e> Int)
keep f = f

-- 前の周の閉包をそのまま持ち越す。`prev`の型も`next`の型も、本体を読み終えてからrow変数で合う
staleClosure : Unit -> <Panic> Int
staleClosure () =
  let go prev n =
    let New a = Arena.new ()
    let (old, next) = finish a (fn rg ->
      let r = ref rg (n * 1111)
      let old = prev ()
      (old, keep (fn () -> get r)))
    if n == 0 then old else go next (n - 1) + old
  go (keep (fn () -> 0)) 3

total : List (Ref h Int) -> <Heap h, Panic> Int
total cells = match cells with
  | [] -> 0
  | r :: rest -> get r + total rest

-- 前の周のセルを、型引数で持ち越す
staleCells : Unit -> <Panic> Int
staleCells () =
  let go cells n =
    let New a = Arena.new ()
    let (s, next) = finish a (fn rg ->
      let s = total cells
      (s, [ref rg n]))
    if n == 0 then s else go next (n - 1) + s
  go [] 3

main : Unit -> <IO, Panic> Unit
main () =
  let go prev n =
    let New a = Arena.new ()
    let (old, next) = finish a (fn rg ->
      let r = ref rg (n * 1111)
      let old = runSlot prev
      (old, put (fn () -> get r)))
    if n == 0 then old else go next (n - 1) + old
  println (show (go (Slot None) 3))
