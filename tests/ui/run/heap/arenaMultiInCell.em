-- `Heap h`を持つ`multi`の継続をセルに入れ、後の`within`の中で何度も再開する
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, Heap, Ref, Region, NewArena (..), within, finish, close, ref, get, set)
import std.List

effect Choose where
  multi choose : Unit -> Bool

bump : Region h -> Ref h Int -> <Choose, Heap h, Panic> Int
bump rg r =
  let _ = choose ()
  let extra = ref rg 100
  set r (get r + 1)
  get r + get extra - 100

stored : Region h -> <Heap h, Panic> List Int
stored rg =
  let r = ref rg 10
  let saved = ref rg None
  let first = handle bump rg r with
    | ctl choose () k ->
      set saved (Some k)
      []
    | return x -> [x]
  match get saved with
    | Some k -> List.append first (List.append (k True) (k False))
    | None -> first

-- the continuation goes on inside a second `within` of the same arena
data Cont h = Cont (Ref h Int) (Ref h (Option (Bool -> <Heap h, Panic> List Int)))

save : Region h -> <Heap h, Panic> Cont h
save rg =
  let r = ref rg 0
  let saved = ref rg None
  let _ = handle bump rg r with
    | ctl choose () k ->
      set saved (Some k)
      []
    | return x -> [x]
  Cont r saved

go : Cont h -> <Heap h, Panic> List Int
go (Cont r saved) = match get saved with
  | Some k ->
    let a = k True
    set r (get r + 10)
    let b = k False
    set r 30
    List.append (k True) (List.append b a)
  | None -> []

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let (c, a) = within a save
  let (xs, a) = within a (fn _ -> go c)
  println (show xs)
  close a
  let New b = Arena.new ()
  println (show (List.map (fn n -> if n == 11 then 11 else n - 10) (finish b stored)))
